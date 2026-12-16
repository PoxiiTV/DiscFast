//! DiscFast's PIN lock: with a PIN set, the window shows only this screen
//! when DiscFast starts and each time it comes back from the tray, until
//! the PIN is typed. The PIN itself is kept sealed (`yapfast_core::app_lock`)
//! in `layout.json`'s `app_pin`. Settings → Window sets, changes and removes
//! it.

use std::time::{Duration, Instant};

use iced::{
    Alignment, Background, Border, Color, Element, Length, Shadow, Task, Vector,
    widget::{Space, column, container, mouse_area, operation, row, stack, text, text_input},
};
use yapfast_core::app_lock::{opens, seal, valid};

use crate::{
    after,
    app::{App, Message},
    controls::{Kind, action, field},
    ctx::Ctx,
    fonts::BOLD,
    pictures::Icon,
    style::fill,
    theme::Theme,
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
    pub(crate) typed: String,
    pub(crate) wrong: bool,
    /// How many digits the wrong PIN had, which show red.
    missed: usize,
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
    /// A click anywhere on the lock screen: the keys go to the PIN again.
    Focus,
    Waited,
    New(String),
    Repeat(String),
    Current(String),
    Save,
    Remove,
}

impl Lock {
    pub(crate) fn waits(&self) -> bool {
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
            if lock.waits() {
                return Task::none();
            }
            lock.typed = digits(typed);
            lock.wrong = false;
            // As a phone's: with the PIN's last digit it opens, or counts
            // as a wrong one. A PIN sealed before its length was kept opens
            // as soon as it's typed, and Enter counts the wrong ones.
            match sealed.as_deref().map(yapfast_core::app_lock::digits) {
                Some(Some(length)) if lock.typed.len() >= length => return unlock(app),
                Some(None) if lock.typed.len() >= 4 => {
                    if sealed
                        .as_deref()
                        .is_some_and(|sealed| opens(sealed, &lock.typed))
                    {
                        return unlock(app);
                    }
                }
                _ => {}
            }
        }
        Event::Unlock => return unlock(app),
        Event::Focus => return operation::focus(PIN),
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

/// Tries what's typed: it opens, or it's one more wrong PIN.
fn unlock(app: &mut App) -> Task<Message> {
    let sealed = app.layout.prefs.app_pin.clone();
    let lock = &mut app.lock;
    if lock.waits() || lock.typed.is_empty() {
        return Task::none();
    }
    let Some(sealed) = sealed else {
        lock.locked = false;
        return Task::none();
    };
    if opens(&sealed, &lock.typed) {
        // Sealed again with its length, for a PIN sealed before 0.5.6.
        if yapfast_core::app_lock::digits(&sealed).is_none() {
            let again = seal(&lock.typed);
            crate::layout::store(app.client.root(), "app_pin", &again);
            app.layout.prefs.app_pin = Some(again);
        }
        let lock = &mut app.lock;
        lock.locked = false;
        lock.fails = 0;
        lock.typed.clear();
        return operation::focus(crate::composer::COMPOSER);
    }
    lock.missed = lock.typed.len();
    lock.typed.clear();
    lock.wrong = true;
    lock.fails += 1;
    if lock.fails % TRIES == 0 {
        lock.waiting = Some(Instant::now() + WAIT);
        return after(WAIT, Message::Lock(Event::Waited));
    }
    operation::focus(PIN)
}

/// The whole window while it's locked: the logo, the name, a dot for each
/// digit typed and a line under them. The field taking the keys is unseen
/// over the dots; a click anywhere gives it the keys again.
pub fn view<'a>(cx: Ctx<'a>) -> Element<'a, Message> {
    let theme = cx.look.theme;
    let lock = cx.lock;
    let below = if lock.waits() {
        text("Too many tries. Wait 30 seconds.").color(theme.danger)
    } else if lock.wrong {
        text("Wrong PIN.").color(theme.danger)
    } else {
        text("Enter your PIN").color(theme.muted)
    };
    let body = column![
        cx.look.glyph(Icon::Logo, 56, theme.accent).boxed(56),
        Space::new().height(4),
        text("DiscFast").size(20).font(BOLD).color(theme.text),
        Space::new().height(24),
        keys(
            lock,
            dots(
                theme,
                if lock.wrong {
                    lock.missed
                } else {
                    lock.typed.len()
                },
                lock.wrong
            )
        ),
        Space::new().height(10),
        below.size(13),
    ]
    .spacing(6)
    .align_x(Alignment::Center);
    let rail = theme.rail;
    mouse_area(
        container(body)
            .center(Length::Fill)
            .style(move |_| fill(rail)),
    )
    .on_press(Message::Lock(Event::Focus))
    .into()
}

/// The dots' width, which the unseen field spans.
const KEYS: f32 = 220.0;
/// A dot's side.
const DOT: f32 = 12.0;

/// The PIN's field, unseen, over the dots: it takes the keys.
fn keys<'a>(lock: &Lock, dots: Element<'a, Message>) -> Element<'a, Message> {
    let mut input = text_input("", &lock.typed)
        .id(PIN)
        .secure(true)
        .width(KEYS)
        .size(1)
        .padding(0)
        .style(|_, _| text_input::Style {
            background: Background::Color(Color::TRANSPARENT),
            border: Border::default(),
            icon: Color::TRANSPARENT,
            placeholder: Color::TRANSPARENT,
            value: Color::TRANSPARENT,
            selection: Color::TRANSPARENT,
        });
    if !lock.waits() {
        input = input
            .on_input(|typed| Message::Lock(Event::Type(typed)))
            .on_submit(Message::Lock(Event::Unlock));
    }
    stack![
        container(dots).center_x(KEYS).center_y(30),
        container(input).center_y(30)
    ]
    .into()
}

/// A dot for each digit typed, glowing in the accent (after a wrong PIN,
/// one for each of its digits in the danger's ink), and empty ones up to
/// four.
fn dots<'a>(theme: &Theme, typed: usize, wrong: bool) -> Element<'a, Message> {
    let ink = if wrong { theme.danger } else { theme.accent };
    let line = theme.outline;
    let full = typed;
    let mut dots = row![].spacing(DOT * 0.9).align_y(Alignment::Center);
    for at in 0..full.max(4) {
        let lit = at < full;
        dots = dots.push(
            container(Space::new())
                .width(DOT)
                .height(DOT)
                .style(move |_| container::Style {
                    background: lit.then_some(Background::Color(ink)),
                    border: Border {
                        color: if lit { ink } else { line },
                        width: 2.0,
                        radius: (DOT / 2.0).into(),
                    },
                    shadow: if lit {
                        Shadow {
                            color: Color { a: 0.55, ..ink },
                            offset: Vector::ZERO,
                            blur_radius: 10.0,
                        }
                    } else {
                        Shadow::default()
                    },
                    ..Default::default()
                }),
        );
    }
    dots.into()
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
