//! DiscFast's PIN lock: with a PIN set, the window shows only this screen
//! when DiscFast starts and each time it comes back from the tray, until
//! the PIN is typed. The PIN itself is kept sealed (`yapfast_core::app_lock`)
//! in `layout.json`'s `app_pin`. Settings → Window sets, changes and removes
//! it.

use std::time::{Duration, Instant};

use iced::{
    Alignment, Element, Length, Task,
    widget::{column, container, operation, row, text},
};
use yapfast_core::app_lock::{opens, seal, valid};

use crate::{
    after,
    app::{App, Message},
    controls::{Kind, action, field},
    ctx::Ctx,
    fonts::BOLD,
    pictures::Icon,
    style::{card_shadow, fill, rounded},
};

/// The lock screen's field, and Settings' three.
pub const PIN: &str = "app-lock-pin";
const NEW: &str = "app-lock-new";
const REPEAT: &str = "app-lock-repeat";
const CURRENT: &str = "app-lock-current";

/// Wrong PINs in a row before the screen makes you wait, and for how long.
const TRIES: u32 = 5;
const WAIT: Duration = Duration::from_secs(30);

/// The lock and Settings' PIN fields.
#[derive(Debug, Default)]
pub struct Lock {
    pub locked: bool,
    typed: String,
    wrong: bool,
    fails: u32,
    waiting: Option<Instant>,
    new: String,
    repeat: String,
    current: String,
    /// What the last Save or Remove said, and whether it went wrong.
    note: Option<(&'static str, bool)>,
}

#[derive(Clone, Debug)]
pub enum Event {
    Type(String),
    Unlock,
    Waited,
    New(String),
    Repeat(String),
    Current(String),
    Save,
    Remove,
}

impl Lock {
    fn waits(&self) -> bool {
        self.waiting.is_some_and(|until| Instant::now() < until)
    }
}

/// Locks the window while a PIN is set: at start and as it goes to the tray.
pub fn relock(app: &mut App) {
    let lock = &mut app.lock;
    lock.locked = app.layout.prefs.app_pin.is_some();
    lock.typed.clear();
    lock.wrong = false;
}

/// Only digits, at most 8 of them.
fn digits(typed: String) -> String {
    typed.chars().filter(char::is_ascii_digit).take(8).collect()
}

pub fn update(app: &mut App, event: Event) -> Task<Message> {
    let sealed = app.layout.prefs.app_pin.clone();
    let lock = &mut app.lock;
    match event {
        Event::Type(typed) => {
            lock.typed = digits(typed);
            lock.wrong = false;
        }
        Event::Unlock => {
            if lock.waits() || lock.typed.is_empty() {
                return Task::none();
            }
            if sealed
                .as_deref()
                .is_none_or(|sealed| opens(sealed, &lock.typed))
            {
                lock.locked = false;
                lock.fails = 0;
                lock.typed.clear();
                return operation::focus(crate::composer::COMPOSER);
            }
            lock.typed.clear();
            lock.wrong = true;
            lock.fails += 1;
            if lock.fails % TRIES == 0 {
                lock.waiting = Some(Instant::now() + WAIT);
                return after(WAIT, Message::Lock(Event::Waited));
            }
            return operation::focus(PIN);
        }
        Event::Waited => {
            lock.waiting = None;
            lock.wrong = false;
            return operation::focus(PIN);
        }
        Event::New(typed) => lock.new = digits(typed),
        Event::Repeat(typed) => lock.repeat = digits(typed),
        Event::Current(typed) => lock.current = digits(typed),
        Event::Save => {
            let current_ok = sealed
                .as_deref()
                .is_none_or(|sealed| opens(sealed, &lock.current));
            lock.note = Some(if !current_ok {
                ("The current PIN is wrong.", true)
            } else if !valid(&lock.new) {
                ("A PIN is 4 to 8 digits.", true)
            } else if lock.new != lock.repeat {
                ("The PINs don't match.", true)
            } else {
                let sealed = seal(&lock.new);
                crate::layout::store(app.client.root(), "app_pin", &sealed);
                app.layout.prefs.app_pin = Some(sealed);
                lock.new.clear();
                lock.repeat.clear();
                lock.current.clear();
                ("PIN saved.", false)
            });
        }
        Event::Remove => {
            if sealed
                .as_deref()
                .is_some_and(|sealed| opens(sealed, &lock.current))
            {
                crate::layout::store(app.client.root(), "app_pin", None::<String>);
                app.layout.prefs.app_pin = None;
                lock.current.clear();
                lock.note = Some(("PIN removed.", false));
            } else {
                lock.note = Some(("The current PIN is wrong.", true));
            }
        }
    }
    Task::none()
}

/// The whole window while it's locked.
pub fn view<'a>(cx: Ctx<'a>) -> Element<'a, Message> {
    let theme = cx.look.theme;
    let lock = cx.lock;
    let waits = lock.waits();
    let mark = cx
        .look
        .glyph(Icon::Lock, 36, theme.accent)
        .boxed(72)
        .style({
            let raised = theme.raised;
            move |_| rounded(raised, 24)
        });
    let mut pin = field(theme, PIN, "Your PIN", &lock.typed, true, !waits)
        .size(22)
        .padding([10, 14])
        .align_x(Alignment::Center);
    if !waits {
        pin = pin
            .on_input(|typed| Message::Lock(Event::Type(typed)))
            .on_submit(Message::Lock(Event::Unlock));
    }
    let said = if waits {
        Some("Too many tries. Wait 30 seconds.")
    } else {
        lock.wrong.then_some("Wrong PIN.")
    };
    let mut body = column![
        mark,
        text("DiscFast is locked")
            .size(22)
            .font(BOLD)
            .color(theme.text),
        text("Enter your PIN to continue.")
            .size(15)
            .color(theme.secondary),
        pin,
    ]
    .spacing(14)
    .align_x(Alignment::Center);
    if let Some(said) = said {
        body = body.push(crate::form::error(theme, said));
    }
    body = body.push(
        action(
            theme,
            "Unlock",
            Kind::Primary,
            (!waits && !lock.typed.is_empty()).then_some(Message::Lock(Event::Unlock)),
        )
        .wide(40.0),
    );
    let card = container(body).padding(32).width(340).style({
        let chat = theme.chat;
        move |_| container::Style {
            shadow: card_shadow(),
            ..rounded(chat, 16)
        }
    });
    let rail = theme.rail;
    container(card)
        .center(Length::Fill)
        .style(move |_| fill(rail))
        .into()
}

/// Settings' fields: the current PIN while one is set, a new one twice,
/// Save, and Remove while one is set.
pub fn settings<'a>(cx: &Ctx<'a>, set: bool) -> Element<'a, Message> {
    let theme = cx.look.theme;
    let lock = cx.lock;
    let input =
        |id: &'static str, hint: &'static str, value: &'a str, make: fn(String) -> Event| {
            field(theme, id, hint, value, true, true)
                .on_input(move |typed| Message::Lock(make(typed)))
                .on_submit(Message::Lock(Event::Save))
                .width(Length::Fill)
        };
    let mut fields = row![].spacing(8);
    if set {
        fields = fields.push(input(CURRENT, "Current PIN", &lock.current, Event::Current));
    }
    fields = fields
        .push(input(NEW, "New PIN", &lock.new, Event::New))
        .push(input(REPEAT, "Repeat the PIN", &lock.repeat, Event::Repeat));
    let mut buttons = row![action(
        theme,
        if set { "Change PIN" } else { "Save PIN" },
        Kind::Primary,
        Some(Message::Lock(Event::Save)),
    )]
    .spacing(8);
    if set {
        buttons = buttons.push(action(
            theme,
            "Remove PIN",
            Kind::Danger,
            Some(Message::Lock(Event::Remove)),
        ));
    }
    let mut body = column![fields, buttons].spacing(10);
    if let Some((said, wrong)) = lock.note {
        body = body.push(if wrong {
            crate::form::error(theme, said)
        } else {
            text(said).size(14).color(theme.accent)
        });
    }
    body.into()
}
