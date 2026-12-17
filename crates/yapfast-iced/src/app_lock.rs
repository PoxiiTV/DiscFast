//! DiscFast's PIN lock: with a PIN set, the window shows only this screen
//! when DiscFast starts and each time it comes back from the tray, until
//! the PIN is typed. The PIN is kept sealed beside the Discord logins
//! (`yapfast_core::app_lock::Kept`), with the wrong PINs in a row and the
//! wait they earned, so neither a settings file nor a restart lifts it.
//! Settings → DiscFast+ sets, changes and removes it.

use std::time::Duration;

use iced::{
    Alignment, Background, Border, Color, Element, Length, Shadow, Task, Vector,
    widget::{Space, column, container, mouse_area, operation, row, stack, text, text_input},
};
use yapfast_core::app_lock::{Kept, opens, seal, valid, wait_after};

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

/// The lock and Settings' PIN fields.
#[derive(Debug, Default)]
pub struct Lock {
    pub locked: bool,
    /// The lock as kept beside the logins, while a PIN is set.
    kept: Option<Kept>,
    pub(crate) typed: String,
    pub(crate) wrong: bool,
    /// How many digits the wrong PIN had, which show red.
    missed: usize,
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

/// What [`Lock::attempt`] made of a PIN.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Attempt {
    Opened,
    Wrong,
    /// Too many wrong: nothing opens until the wait ends.
    Wait,
}

/// Now, in Unix seconds.
fn now() -> u64 {
    yapfast_core::clock::now_ms() / 1000
}

impl Lock {
    /// Whether a PIN is set.
    pub fn set(&self) -> bool {
        self.kept.is_some()
    }

    /// The seconds left to wait after too many wrong PINs.
    fn left(&self) -> u64 {
        self.kept
            .as_ref()
            .map_or(0, |kept| kept.until.saturating_sub(now()))
    }

    pub(crate) fn waits(&self) -> bool {
        self.left() > 0
    }

    /// The PIN tried for what asks it besides the lock screen (the remote
    /// control's panel): a wrong one counts as the lock screen's do, so
    /// every fifth makes both wait longer, and nothing is tried meanwhile.
    pub fn attempt(&mut self, pin: &str) -> Attempt {
        if self.waits() {
            return Attempt::Wait;
        }
        let Some(kept) = self.kept.as_mut() else {
            return Attempt::Wrong;
        };
        if opens(&kept.sealed, pin) {
            kept.fails = 0;
            kept.until = 0;
            save(Some(kept));
            return Attempt::Opened;
        }
        kept.fails += 1;
        let wait = wait_after(kept.fails);
        if wait > 0 {
            kept.until = now() + wait;
        }
        save(Some(kept));
        if wait > 0 {
            Attempt::Wait
        } else {
            Attempt::Wrong
        }
    }

    /// When the wait after too many wrong PINs ends, in Unix seconds.
    pub fn waits_until(&self) -> u64 {
        self.kept.as_ref().map_or(0, |kept| kept.until)
    }

    #[cfg(test)]
    pub(crate) fn sealed(&self) -> Option<String> {
        self.kept.as_ref().map(|kept| kept.sealed.clone())
    }
}

#[cfg(not(test))]
fn load() -> Option<Kept> {
    yapfast_core::app_lock::load()
}

#[cfg(not(test))]
fn save(kept: Option<&Kept>) -> bool {
    yapfast_core::app_lock::save(kept)
}

// The tests keep the lock in memory, each on its own thread, and never in
// the computer's credential store.
#[cfg(test)]
thread_local! {
    static KEPT: std::cell::RefCell<Option<Kept>> = const { std::cell::RefCell::new(None) };
}

#[cfg(test)]
fn load() -> Option<Kept> {
    KEPT.with(|kept| kept.borrow().clone())
}

#[cfg(test)]
fn save(kept: Option<&Kept>) -> bool {
    KEPT.with(|slot| *slot.borrow_mut() = kept.cloned());
    true
}

/// At start: the lock as kept, and a PIN that 0.5.5 to 0.5.7 kept in
/// `layout.json` moved beside the logins; then the window locks.
pub fn start(app: &mut App) {
    app.lock.kept = load();
    if let Some(sealed) = app.layout.prefs.app_pin.take() {
        let kept = app.lock.kept.clone().unwrap_or(Kept {
            sealed,
            ..Kept::default()
        });
        if save(Some(&kept)) {
            crate::layout::store(app.client.root(), "app_pin", None::<String>);
        } else {
            // No store to move it to: it stays where it was.
            app.layout.prefs.app_pin = Some(kept.sealed.clone());
        }
        app.lock.kept = Some(kept);
    }
    relock(app);
}

/// Locks the window while a PIN is set: at start and as it goes to the tray.
pub fn relock(app: &mut App) {
    let lock = &mut app.lock;
    lock.locked = lock.kept.is_some();
    lock.typed.clear();
    lock.wrong = false;
}

/// Only digits, at most 8 of them.
fn digits(typed: String) -> String {
    typed.chars().filter(char::is_ascii_digit).take(8).collect()
}

pub fn update(app: &mut App, event: Event) -> Task<Message> {
    let sealed = app.lock.kept.as_ref().map(|kept| kept.sealed.clone());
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
                let kept = Kept {
                    sealed: seal(&lock.new),
                    ..Kept::default()
                };
                if save(Some(&kept)) {
                    lock.kept = Some(kept);
                    lock.new.clear();
                    lock.repeat.clear();
                    lock.current.clear();
                    ("PIN saved.", false)
                } else {
                    ("The PIN couldn't be saved.", true)
                }
            });
        }
        Event::Remove => {
            lock.note = Some(
                if !sealed
                    .as_deref()
                    .is_some_and(|sealed| opens(sealed, &lock.current))
                {
                    ("The current PIN is wrong.", true)
                } else if save(None) {
                    lock.kept = None;
                    lock.current.clear();
                    ("PIN removed.", false)
                } else {
                    ("The PIN couldn't be removed.", true)
                },
            );
        }
    }
    Task::none()
}

/// Tries what's typed: it opens, or it's one more wrong PIN, kept, and each
/// fifth makes the screen wait longer.
fn unlock(app: &mut App) -> Task<Message> {
    let lock = &mut app.lock;
    if lock.waits() || lock.typed.is_empty() {
        return Task::none();
    }
    let Some(kept) = lock.kept.as_mut() else {
        lock.locked = false;
        return Task::none();
    };
    if opens(&kept.sealed, &lock.typed) {
        // Sealed again with its length, for a PIN sealed before 0.5.6.
        if yapfast_core::app_lock::digits(&kept.sealed).is_none() {
            kept.sealed = seal(&lock.typed);
        }
        kept.fails = 0;
        kept.until = 0;
        save(Some(kept));
        lock.locked = false;
        lock.typed.clear();
        return operation::focus(crate::composer::COMPOSER);
    }
    kept.fails += 1;
    let wait = wait_after(kept.fails);
    if wait > 0 {
        kept.until = now() + wait;
    }
    save(Some(kept));
    lock.missed = lock.typed.len();
    lock.typed.clear();
    lock.wrong = true;
    if wait > 0 {
        return after(Duration::from_secs(wait), Message::Lock(Event::Waited));
    }
    operation::focus(PIN)
}

/// The whole window while it's locked: the logo, the name, a dot for each
/// digit typed and a line under them. The field taking the keys is unseen
/// over the dots; a click anywhere gives it the keys again.
pub fn view<'a>(cx: Ctx<'a>) -> Element<'a, Message> {
    let theme = cx.look.theme;
    let lock = cx.lock;
    let below: Element<'a, Message> = if lock.waits() {
        // The wait counts down by itself, each second, to the usual line.
        let until = lock.kept.as_ref().map_or(0, |kept| kept.until);
        let (danger, muted) = (theme.danger, theme.muted);
        crate::widgets::live_text(Duration::from_secs(1), move || {
            match until.saturating_sub(now()) {
                0 => yapfast_iced_kit::i18n::tr("Enter your PIN").into_owned(),
                left => yapfast_iced_kit::i18n::tr(&format!(
                    "Too many tries. Wait {}:{:02}.",
                    left / 60,
                    left % 60
                ))
                .into_owned(),
            }
        })
        .ink(move || if until > now() { danger } else { muted })
        .size(13)
        .into()
    } else if lock.wrong {
        text("Wrong PIN.").size(13).color(theme.danger).into()
    } else {
        text("Enter your PIN").size(13).color(theme.muted).into()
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
        below,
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
