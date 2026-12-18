//! DiscFast+'s chat export in the window: the dialog that follows it, with
//! how many messages and files are saved so far, and where it went.

use iced::{
    Alignment, Element, Length, Task,
    widget::{Space, column, row, text},
};
use yapfast_core::application::Action;

use crate::{
    app::{App, Message},
    controls::{Kind, action},
    ctx::Ctx,
    fonts::BOLD,
    pictures::Icon,
};

#[derive(Clone, Debug)]
pub enum Event {
    Stop,
    Close,
    /// Opens the saved page in the browser.
    Open,
    /// Opens the folder it was saved in.
    Folder,
}

pub fn update(app: &mut App, event: Event) -> Task<Message> {
    let page = app
        .client
        .state()
        .export
        .as_ref()
        .and_then(|job| job.result.clone())
        .and_then(Result::ok);
    match event {
        Event::Stop => app.client.dispatch(Action::StopExport),
        Event::Close => app.client.dispatch(Action::CloseExport),
        Event::Open => {
            if let Some(page) = page {
                crate::browser::open(&page);
            }
        }
        Event::Folder => {
            if let Some(folder) = page
                .as_deref()
                .and_then(|page| std::path::Path::new(page).parent())
            {
                crate::browser::open(&folder.to_string_lossy());
            }
        }
    }
    app.sync()
}

pub fn view<'a>(cx: Ctx<'a>) -> Option<Element<'a, Message>> {
    let job = cx.state.export.as_ref()?;
    let theme = cx.look.theme;
    let count = |number: usize| {
        let digits = number.to_string();
        let mut grouped = String::new();
        for (index, digit) in digits.chars().enumerate() {
            if index > 0 && (digits.len() - index) % 3 == 0 {
                grouped.push('.');
            }
            grouped.push(digit);
        }
        grouped
    };
    let saved = yapfast_iced_kit::i18n::tr(&format!(
        "{} messages and {} files saved",
        count(job.messages),
        count(job.files)
    ))
    .into_owned();
    let mut body = column![
        row![
            cx.look.glyph(Icon::Download, 20, theme.accent).boxed(20),
            text("Export chat")
                .size(18)
                .font(BOLD)
                .color(theme.text)
                .width(Length::Fill),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
        text(job.title.clone())
            .size(15)
            .font(BOLD)
            .color(theme.text),
    ]
    .spacing(12)
    .padding(20);
    let buttons = match &job.result {
        None => {
            body = body
                .push(text(saved).size(14).color(theme.secondary))
                .push(
                    text("Every message from the first, with its pictures, videos and files. A long chat takes a while.")
                        .size(13)
                        .color(theme.muted),
                );
            row![
                Space::new().width(Length::Fill),
                action(
                    theme,
                    "Stop",
                    Kind::Danger,
                    Some(Message::Export(Event::Stop))
                ),
            ]
        }
        Some(Ok(page)) => {
            body = body.push(text(saved).size(14).color(theme.live)).push(
                text(std::path::Path::new(page).parent().map_or_else(
                    || page.clone(),
                    |folder| folder.to_string_lossy().into_owned(),
                ))
                .size(12)
                .color(theme.muted)
                .wrapping(text::Wrapping::Glyph),
            );
            row![
                Space::new().width(Length::Fill),
                action(
                    theme,
                    "Close",
                    Kind::Ghost,
                    Some(Message::Export(Event::Close))
                ),
                action(
                    theme,
                    "Open folder",
                    Kind::Plain,
                    Some(Message::Export(Event::Folder))
                ),
                action(
                    theme,
                    "Open",
                    Kind::Primary,
                    Some(Message::Export(Event::Open))
                ),
            ]
        }
        Some(Err(error)) => {
            body = body.push(text(error.clone()).size(14).color(theme.danger));
            row![
                Space::new().width(Length::Fill),
                action(
                    theme,
                    "Close",
                    Kind::Primary,
                    Some(Message::Export(Event::Close))
                ),
            ]
        }
    };
    body = body.push(buttons.spacing(8));
    Some(crate::dialog::dialog(
        theme,
        body.into(),
        460.0,
        // Clicking beside it doesn't stop an export under way.
        if job.result.is_some() {
            Message::Export(Event::Close)
        } else {
            Message::Nothing
        },
    ))
}
