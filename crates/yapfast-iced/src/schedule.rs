//! DiscFast+'s scheduled messages in the window: the composer's clock, the
//! dialog that chooses when the draft goes, and the messages waiting in the
//! open room. The core keeps and sends them (`application::scheduled`).

use std::time::Duration;

use chrono::{Datelike, Local, NaiveDate, NaiveTime, TimeZone};
use iced::{
    Alignment, Element, Length, Task,
    widget::{Space, column, container, row, scrollable, text},
};
use yapfast_core::application::Action;

use crate::{
    app::{App, Message},
    controls::{Kind, action, field},
    ctx::Ctx,
    fonts::BOLD,
    pictures::Icon,
};

/// How often the scheduled messages are looked at while any wait.
pub const EVERY: Duration = Duration::from_secs(15);

const DAY_FIELD: &str = "schedule-day";
const TIME_FIELD: &str = "schedule-time";

/// The dialog's state while it's open.
#[derive(Debug, Default)]
pub struct ScheduleUi {
    pub open: bool,
    day: String,
    time: String,
    wrong: bool,
}

#[derive(Clone, Debug)]
pub enum Event {
    Open,
    Close,
    Day(String),
    Time(String),
    /// In this many minutes.
    In(u64),
    /// Tomorrow at nine in the morning.
    Tomorrow,
    /// At the day and time written.
    At,
    Cancel(String),
    /// The clock: those due go.
    Tick,
}

pub fn update(app: &mut App, event: Event) -> Task<Message> {
    let now = Local::now();
    match event {
        Event::Open => {
            let later = now + chrono::Duration::hours(1);
            app.schedule = ScheduleUi {
                open: true,
                day: later.format("%d/%m").to_string(),
                time: later.format("%H:%M").to_string(),
                wrong: false,
            };
            Task::none()
        }
        Event::Close => {
            app.schedule.open = false;
            Task::none()
        }
        Event::Day(day) => {
            app.schedule.day = day;
            app.schedule.wrong = false;
            Task::none()
        }
        Event::Time(time) => {
            app.schedule.time = time;
            app.schedule.wrong = false;
            Task::none()
        }
        Event::In(minutes) => {
            let at = yapfast_core::clock::now_ms() + minutes * 60_000;
            schedule(app, at)
        }
        Event::Tomorrow => {
            let tomorrow = now.date_naive().succ_opt().unwrap_or(now.date_naive());
            match local_ms(
                tomorrow,
                NaiveTime::from_hms_opt(9, 0, 0).unwrap_or_default(),
            ) {
                Some(at) => schedule(app, at),
                None => Task::none(),
            }
        }
        Event::At => match chosen(&app.schedule.day, &app.schedule.time, now) {
            Some(at) => schedule(app, at),
            None => {
                app.schedule.wrong = true;
                Task::none()
            }
        },
        Event::Cancel(id) => {
            app.client.dispatch(Action::Unschedule(id));
            app.sync()
        }
        Event::Tick => {
            app.client.dispatch(Action::SendDue);
            app.sync()
        }
    }
}

/// Keeps the draft for `at`; the dialog closes once the core took it, and
/// stays, with the core's reason in the room, when it didn't.
fn schedule(app: &mut App, at: u64) -> Task<Message> {
    let before = app.client.state().scheduled.len();
    app.client.dispatch(Action::Schedule(at));
    if app.client.state().scheduled.len() > before {
        app.schedule.open = false;
    }
    app.sync()
}

/// A day and time in this computer's time zone, in Unix milliseconds.
fn local_ms(day: NaiveDate, time: NaiveTime) -> Option<u64> {
    let at = Local.from_local_datetime(&day.and_time(time)).earliest()?;
    u64::try_from(at.timestamp_millis()).ok()
}

/// The moment `day` (`24/12`, or `24/12/2027`) and `time` (`18:30`, `9`)
/// name; a day already gone this year is next year's.
fn chosen(day: &str, time: &str, now: chrono::DateTime<Local>) -> Option<u64> {
    let numbers = |text: &str, split: &[char]| -> Option<Vec<u32>> {
        text.trim()
            .split(split)
            .map(|part| part.trim().parse().ok())
            .collect()
    };
    let day = numbers(day, &['/', '-', '.'])?;
    let time = numbers(time, &[':', '.', 'h'])
        .or_else(|| numbers(time.trim_end_matches(['h', 'H']), &[':']))?;
    let (hour, minute) = match time.as_slice() {
        [hour] => (*hour, 0),
        [hour, minute] => (*hour, *minute),
        _ => return None,
    };
    let time = NaiveTime::from_hms_opt(hour, minute, 0)?;
    let date = match day.as_slice() {
        [day, month] => {
            let this_year = NaiveDate::from_ymd_opt(now.year(), *month, *day)?;
            if this_year < now.date_naive() {
                NaiveDate::from_ymd_opt(now.year() + 1, *month, *day)?
            } else {
                this_year
            }
        }
        [day, month, year] => {
            let year = if *year < 100 { 2000 + *year } else { *year };
            NaiveDate::from_ymd_opt(i32::try_from(year).ok()?, *month, *day)?
        }
        _ => return None,
    };
    local_ms(date, time)
}

/// When a message goes, as the list says it: `24/12 18:30`.
fn when(at: u64) -> String {
    Local
        .timestamp_millis_opt(i64::try_from(at).unwrap_or_default())
        .single()
        .map(|at| at.format("%d/%m %H:%M").to_string())
        .unwrap_or_default()
}

pub fn view<'a>(ui: &'a ScheduleUi, cx: Ctx<'a>) -> Option<Element<'a, Message>> {
    if !ui.open {
        return None;
    }
    let theme = cx.look.theme;
    let sunken = theme.sunken;
    let state = cx.state;
    let room = state.selected.as_deref().unwrap_or_default();
    let draft = state.draft().trim();
    let preview: String = draft.chars().take(240).collect();
    let mut body = column![
        row![
            text("Schedule message")
                .size(18)
                .font(BOLD)
                .color(theme.text)
                .width(Length::Fill),
            cx.look
                .icon_button(Icon::X, "Close", Message::Schedule(Event::Close)),
        ]
        .align_y(Alignment::Center),
    ]
    .spacing(14)
    .padding(20);
    body = body.push(if draft.is_empty() {
        Element::from(
            text("Write the message first, then schedule it.")
                .size(14)
                .color(theme.secondary),
        )
    } else {
        container(text(preview).size(14).color(theme.text))
            .padding([10, 12])
            .width(Length::Fill)
            .style(move |_| crate::style::rounded(sunken, 6))
            .into()
    });
    let ready = !draft.is_empty();
    let quick = |label: &'static str, event: Event| {
        action(
            theme,
            label,
            Kind::Plain,
            ready.then_some(Message::Schedule(event)),
        )
    };
    body = body.push(
        row![
            quick("In 30 minutes", Event::In(30)),
            quick("In 1 hour", Event::In(60)),
            quick("In 3 hours", Event::In(180)),
            quick("Tomorrow at 9:00", Event::Tomorrow),
        ]
        .spacing(6)
        .wrap(),
    );
    body = body.push(
        row![
            text("Or on").size(14).color(theme.secondary),
            field(theme, DAY_FIELD, "24/12", &ui.day, false, true)
                .on_input(|day| Message::Schedule(Event::Day(day)))
                .on_submit(Message::Schedule(Event::At))
                .width(Length::Fixed(90.0)),
            text("at").size(14).color(theme.secondary),
            field(theme, TIME_FIELD, "18:30", &ui.time, false, true)
                .on_input(|time| Message::Schedule(Event::Time(time)))
                .on_submit(Message::Schedule(Event::At))
                .width(Length::Fixed(80.0)),
            Space::new().width(Length::Fill),
            action(
                theme,
                "Schedule",
                Kind::Primary,
                ready.then_some(Message::Schedule(Event::At)),
            ),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    );
    if ui.wrong {
        body = body.push(
            text("Write the day as 24/12 and the time as 18:30, in the future.")
                .size(13)
                .color(theme.danger),
        );
    }
    let waiting = state.scheduled_in(room);
    if !waiting.is_empty() {
        let mut list = column![
            text("Waiting here")
                .size(13)
                .font(BOLD)
                .color(theme.secondary)
        ]
        .spacing(6);
        for scheduled in waiting {
            let line: String = scheduled
                .body
                .lines()
                .next()
                .unwrap_or_default()
                .chars()
                .take(80)
                .collect();
            list = list.push(
                row![
                    text(when(scheduled.at))
                        .size(13)
                        .font(BOLD)
                        .color(theme.text)
                        .width(Length::Fixed(96.0)),
                    text(line)
                        .size(13)
                        .color(theme.secondary)
                        .width(Length::Fill)
                        .wrapping(text::Wrapping::None),
                    cx.look.icon_button(
                        Icon::X,
                        "Don't send",
                        Message::Schedule(Event::Cancel(scheduled.id.clone())),
                    ),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            );
        }
        body = body.push(scrollable(list).height(Length::Shrink));
    }
    body = body.push(
        text("DiscFast must be open when it's due; in the tray is enough.")
            .size(12)
            .color(theme.muted),
    );
    Some(crate::dialog::dialog(
        theme,
        body.into(),
        580.0,
        Message::Schedule(Event::Close),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_day_and_time_read_as_people_write_them() {
        let now = Local.with_ymd_and_hms(2026, 12, 18, 10, 0, 0).unwrap();
        let at = |day: &str, time: &str| {
            chosen(day, time, now).map(|at| {
                Local
                    .timestamp_millis_opt(at as i64)
                    .unwrap()
                    .format("%Y-%m-%d %H:%M")
                    .to_string()
            })
        };
        assert_eq!(at("24/12", "18:30").as_deref(), Some("2026-12-24 18:30"));
        assert_eq!(at("24-12", "9").as_deref(), Some("2026-12-24 09:00"));
        assert_eq!(at("24/12", "9h").as_deref(), Some("2026-12-24 09:00"));
        // A day gone this year is next year's.
        assert_eq!(at("6/1", "12:00").as_deref(), Some("2027-01-06 12:00"));
        assert_eq!(at("1/2/27", "8:05").as_deref(), Some("2027-02-01 08:05"));
        assert_eq!(at("31/2", "10:00"), None);
        assert_eq!(at("24/12", "25:00"), None);
        assert_eq!(at("mañana", "10:00"), None);
    }
}
