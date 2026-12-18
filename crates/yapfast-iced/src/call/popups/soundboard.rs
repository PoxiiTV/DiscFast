//! The soundboard (`Soundboard`): the sounds of each server this
//! account may play, which also lists the entrance sounds to choose from.

use crate::widgets::scroll_view;
use iced::{
    Alignment, Color, Element, Length, Padding,
    widget::{Space, button, column, container, mouse_area, row, text},
};
use yapfast_core::voice::{self};

use crate::call::Event;
use crate::{
    app::Message,
    controls::{self},
    fonts::BOLD,
    pictures::Icon,
    widgets::{Hover, Pic},
};

pub(crate) const SOUNDBOARD_WIDTH: f32 = 372.0;

pub(super) const SOUNDBOARD_TALLEST: f32 = 440.0;

/// A soundboard row, and a sound's button in it.
pub(super) const SOUND_ROW: f32 = 42.0;

pub(super) const SOUND: f32 = 36.0;

/// A board of sounds: `title`, a note (while there is one, no sound can be
/// chosen), the groups' sounds three to a row under their names, `chosen`'s
/// message for a click on one, and with `extras` hearing it first and its
/// star under the pointer. The call's soundboard, and the entrance sound's
/// choice in Settings.
pub(crate) fn sound_board<'a>(
    ctx: crate::ctx::Ctx<'a>,
    title: &'a str,
    groups: &'a [voice::SoundGroup],
    note: Option<&'a str>,
    extras: bool,
    chosen: impl Fn(&voice::SoundChoice) -> Message,
) -> Element<'a, Message> {
    let theme = ctx.look.theme;
    let mut top = column![text(title).size(16).font(BOLD).color(theme.text)]
        .spacing(4)
        .padding(Padding {
            top: 14.0,
            left: 14.0,
            right: 14.0,
            bottom: 4.0,
        });
    if let Some(note) = note {
        top = top.push(text(note).size(13).color(theme.muted));
    }
    if groups.is_empty() {
        top = top.push(text("Loading sounds...").size(13).color(theme.muted));
    }
    let cell = (SOUNDBOARD_WIDTH - 20.0 - 12.0) / 3.0;
    let mut rows = column![].padding([0, 10]);
    let mut count = 0;
    for group in groups {
        rows = rows.push(
            container(
                text(group.name.to_uppercase())
                    .size(12)
                    .font(BOLD)
                    .color(theme.muted)
                    .wrapping(text::Wrapping::None),
            )
            .height(SOUND_ROW)
            .padding(Padding {
                bottom: 8.0,
                ..Padding::ZERO
            })
            .align_y(Alignment::End),
        );
        count += 1;
        for chunk in group.sounds.chunks(3) {
            let mut line = row![].spacing(6);
            for sound in chunk {
                let press = note.is_none().then(|| chosen(sound));
                line = line.push(sound_button(ctx, sound, cell, press, extras));
            }
            rows = rows.push(container(line).height(SOUND_ROW).align_y(Alignment::Center));
            count += 1;
        }
    }
    let listed = (count.max(1) as f32) * SOUND_ROW + 10.0;
    let room = (SOUNDBOARD_TALLEST - 80.0).max(SOUND_ROW);
    column![
        top,
        scroll_view(rows).height(if listed > room {
            Length::Fixed(room)
        } else {
            Length::Shrink
        })
    ]
    .width(SOUNDBOARD_WIDTH)
    .padding(Padding {
        bottom: 10.0,
        ..Padding::ZERO
    })
    .into()
}

/// A sound to play: its emoji and name; with the pointer on it, a button to
/// hear it first and its star.
fn sound_button<'a>(
    ctx: crate::ctx::Ctx<'a>,
    sound: &'a voice::SoundChoice,
    width: f32,
    press: Option<Message>,
    extras: bool,
) -> Element<'a, Message> {
    let theme = ctx.look.theme;
    let enabled = press.is_some();
    let picture = match &sound.picture {
        Some(url) => ctx.picture(url, 18, 18, false),
        None => emojis::get(&sound.emoji).and_then(|emoji| ctx.emoji_picture(emoji.as_str(), 18)),
    };
    let mut face = row![].spacing(8).align_y(Alignment::Center);
    if let Some(picture) = picture {
        face = face.push(Pic::square(picture, 18.0));
    } else if sound.picture.is_some() {
        face = face.push(Space::new().width(18).height(18));
    }
    face = face.push(
        text(sound.name.as_str())
            .size(14)
            .color(theme.text)
            .wrapping(text::Wrapping::None)
            .width(Length::Fill),
    );
    let (rest, lit) = (theme.button_default, theme.button_default_hover);
    let opacity = if enabled { 1.0 } else { 0.5 };
    let base = button(
        container(face)
            .height(Length::Fill)
            .align_y(Alignment::Center)
            .clip(true)
            .style(move |_| container::Style {
                text_color: None,
                ..Default::default()
            }),
    )
    .padding([0, 10])
    .width(width)
    .height(SOUND)
    .on_press_maybe(press)
    .style(move |_, status| button::Style {
        background: Some(
            crate::style::faded(
                if enabled && controls::lights(status) {
                    lit
                } else {
                    rest
                },
                opacity,
            )
            .into(),
        ),
        border: crate::style::round(8),
        ..Default::default()
    });
    let small = |icon, label: String, tint, ground: Color, message| {
        let face = button(ctx.look.glyph(icon, 15, tint).boxed(26))
            .padding(0)
            .width(26)
            .height(26)
            .on_press(message)
            .style(move |_, _| button::Style {
                background: Some(ground.into()),
                border: crate::style::round(6),
                ..Default::default()
            });
        iced::widget::tooltip(
            face,
            controls::tip(theme, label),
            iced::widget::tooltip::Position::Top,
        )
        .gap(6)
    };
    let star = |ground| {
        let (icon, tint, label) = if sound.favorite {
            (
                Icon::StarFilled,
                crate::style::hex(crate::style::CROWN),
                "Remove from Favorites",
            )
        } else {
            (Icon::Star, theme.secondary, "Add to Favorites")
        };
        small(
            icon,
            label.to_owned(),
            tint,
            ground,
            Message::Call(Event::Favorite(sound.id.clone(), !sound.favorite)),
        )
    };
    let corner = |content: Element<'a, Message>| {
        container(content)
            .padding([0, 4])
            .width(width)
            .height(SOUND)
            .align_x(Alignment::End)
            .align_y(Alignment::Center)
    };
    if !extras {
        return base.into();
    }
    // A favourite's star stays.
    let base: Element<'a, Message> = if sound.favorite {
        iced::widget::stack![base, corner(star(rest).into())].into()
    } else {
        base.into()
    };
    let over = corner(
        row![
            small(
                Icon::Volume,
                format!("Preview {}", sound.name),
                theme.text,
                lit,
                Message::Call(Event::Preview(sound.id.clone())),
            ),
            star(lit),
        ]
        .spacing(4)
        .into(),
    );
    mouse_area(Hover::new(base, over)).into()
}

/// Discord's soundboard in the call: the favourites, the call's
/// server's sounds, others', Discord's own, three to a row. A click
/// plays one for everyone; the pointer on one offers hearing it first
/// and starring it. While deafened, server muted or suppressed, why none
/// plays.
pub(super) fn soundboard<'a>(ctx: crate::ctx::Ctx<'a>) -> Element<'a, Message> {
    let voice = &ctx.state.voice;
    let server_muted = voice
        .participants
        .iter()
        .any(|person| person.local && person.server_muted);
    let note = if voice.deafened {
        Some("Soundboard disabled when deafened")
    } else if server_muted {
        Some("Soundboard disabled when server muted")
    } else if voice.speaking_blocked() {
        Some("Soundboard disabled when suppressed")
    } else {
        None
    };
    let groups = voice.soundboard.as_deref().unwrap_or(&[]);
    let board = sound_board(ctx, "Soundboard", groups, note, true, |sound| {
        Message::Call(Event::Play(sound.id.clone()))
    });
    if !ctx.layout.prefs.own_sounds.unwrap_or(false) {
        return board;
    }
    column![own_sounds(ctx, note.is_none()), board].into()
}

#[cfg(test)]
thread_local! {
    /// A test's folder of sounds, in place of the person's.
    pub(crate) static TEST_FOLDER: std::cell::RefCell<Option<std::path::PathBuf>> =
        const { std::cell::RefCell::new(None) };
}

/// Where DiscFast+'s own sounds are kept: Documents/DiscFast/Sonidos.
pub(crate) fn own_folder() -> std::path::PathBuf {
    #[cfg(test)]
    if let Some(folder) = TEST_FOLDER.with(|folder| folder.borrow().clone()) {
        return folder;
    }
    yapfast_core::documents_folder().join("Sonidos")
}

/// The sound files in [`own_folder`], by name.
fn own_files() -> Vec<(String, std::path::PathBuf)> {
    const KINDS: [&str; 9] = [
        "mp3", "ogg", "opus", "wav", "flac", "m4a", "aac", "webm", "mp4",
    ];
    // ponytail: read on each draw while the soundboard is open; a folder of
    // a few dozen files reads in well under a millisecond.
    let mut files: Vec<(String, std::path::PathBuf)> = std::fs::read_dir(own_folder())
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .and_then(|extension| extension.to_str())
                .is_some_and(|extension| KINDS.contains(&extension.to_lowercase().as_str()))
        })
        .filter_map(|path| {
            let name = path.file_stem()?.to_string_lossy().into_owned();
            Some((name, path))
        })
        .collect();
    files.sort_by_key(|(name, _)| name.to_lowercase());
    files.truncate(60);
    files
}

/// DiscFast+'s own sounds above Discord's: the files in the folder, played
/// into the call for everyone with a click, without Nitro.
fn own_sounds<'a>(ctx: crate::ctx::Ctx<'a>, enabled: bool) -> Element<'a, Message> {
    let theme = ctx.look.theme;
    let files = own_files();
    let mut part = column![
        row![
            text("YOUR SOUNDS")
                .size(12)
                .font(BOLD)
                .color(theme.muted)
                .width(Length::Fill),
            ctx.look.icon_button(
                Icon::Folder,
                "Open the sounds folder",
                Message::Call(Event::OpenSoundsFolder),
            ),
            ctx.look.icon_button(
                Icon::Square,
                "Stop the sound",
                Message::Call(Event::StopFile),
            ),
        ]
        .spacing(4)
        .align_y(Alignment::Center),
    ]
    .spacing(6)
    .padding(Padding {
        top: 12.0,
        left: 14.0,
        right: 10.0,
        bottom: 2.0,
    })
    .width(SOUNDBOARD_WIDTH);
    if files.is_empty() {
        part = part.push(
            text("Put MP3, OGG or WAV files in Documents/DiscFast/Sonidos: they play for everyone in the call.")
                .size(13)
                .color(theme.muted),
        );
        return part.into();
    }
    let (face, hover, ink) = (theme.panel, theme.hover, theme.text);
    let mut pills = row![].spacing(6);
    for (name, path) in files {
        pills = pills.push(
            button(
                text(name)
                    .size(13)
                    .color(ink)
                    .wrapping(text::Wrapping::None),
            )
            .padding([6, 10])
            .on_press_maybe(enabled.then(|| Message::Call(Event::PlayFile(path))))
            .style(move |_, status| button::Style {
                background: Some(
                    if matches!(status, button::Status::Hovered | button::Status::Pressed) {
                        hover
                    } else {
                        face
                    }
                    .into(),
                ),
                border: iced::Border {
                    radius: 8.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            }),
        );
    }
    part.push(pills.wrap().vertical_spacing(6)).into()
}
