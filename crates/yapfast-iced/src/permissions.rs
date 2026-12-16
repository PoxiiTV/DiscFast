//! DiscFast+'s permissions viewer: a member's menu in a server offers View
//! permissions, which lists what they may do in the open channel, as
//! Discord works it out from their roles and the channel's overwrites
//! (`Application::member_permissions`).

use iced::{
    Alignment, Element, Length,
    widget::{column, row, scrollable, text},
};

use crate::{
    app::{App, Message},
    ctx::Ctx,
    dialog::dialog,
    fonts::BOLD,
    pictures::Icon,
};

/// The open viewer: whose, and each permission with whether they hold it.
#[derive(Debug, Default)]
pub struct Shown {
    pub name: String,
    pub held: Vec<(&'static str, bool)>,
}

/// The place `user` is a member of, as their menu acts on it.
fn place(app: &App, user: &str) -> Option<String> {
    app.client
        .app
        .member_place(user)
        .map(str::to_owned)
        .or_else(|| app.client.state().selected.clone())
}

/// What `user` may do where they're a member, if that's a Discord server.
pub fn held(app: &App, user: &str) -> Option<Vec<(&'static str, bool)>> {
    app.client.app.member_permissions(&place(app, user)?, user)
}

pub fn open(app: &mut App, user: &str) {
    let Some(held) = held(app, user) else {
        return;
    };
    let name = app
        .client
        .state()
        .person(user)
        .map_or_else(|| user.to_owned(), |person| person.name);
    app.permissions = Some(Shown { name, held });
}

pub fn close(app: &mut App) {
    app.permissions = None;
}

pub fn view<'a>(shown: &'a Shown, cx: Ctx<'a>) -> Element<'a, Message> {
    let theme = cx.look.theme;
    let mut list = column![].spacing(6);
    for (name, has) in &shown.held {
        let (icon, ink) = if *has {
            (Icon::Check, theme.live)
        } else {
            (Icon::X, theme.danger)
        };
        list = list.push(
            row![
                cx.look.glyph(icon, 16, ink),
                text(*name)
                    .size(14)
                    .color(if *has { theme.text } else { theme.muted }),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        );
    }
    let body = column![
        row![
            text(yapfast_iced_kit::i18n::tr(&format!("{}'s permissions", shown.name)).into_owned())
                .size(18)
                .font(BOLD)
                .color(theme.text)
                .width(Length::Fill),
            cx.look
                .icon_button(Icon::X, "Close", Message::ClosePermissions),
        ]
        .align_y(Alignment::Center),
        text("In this channel, from their roles and the channel's own permissions.")
            .size(13)
            .color(theme.muted),
        scrollable(list).height(Length::Fixed(
            (cx.look.window.height - 220.0).clamp(160.0, 520.0)
        )),
    ]
    .spacing(12)
    .padding(20);
    let width = (cx.look.window.width - 48.0).min(420.0);
    dialog(theme, body.into(), width, Message::ClosePermissions)
}
