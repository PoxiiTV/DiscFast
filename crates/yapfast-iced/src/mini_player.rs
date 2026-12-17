//! DiscFast's mini player, above the account's card: Spain's radio stations
//! and the linked Spotify (`yapfast_core::music`). Folded, one line says what
//! plays, with play and stop; unfolded, the stations to pick from, starred
//! ones first, or Spotify's controls. Settings → DiscFast+ hides it.

use std::time::Duration;

use iced::{
    Alignment, Element, Length, Padding, Task,
    widget::{Space, button, column, container, mouse_area, row, scrollable, text},
};
use yapfast_core::{
    application::Action,
    music::MusicCommand,
    yapfast_discord::{radio::Station, spotify::Command as SpotifyCommand},
};

use crate::{
    app::{App, Message},
    controls::{Kind, action, field},
    ctx::Ctx,
    fonts::BOLD,
    pictures::Icon,
    style::rounded,
};

const SEARCH: &str = "player-search";
/// How often Spotify is asked what plays, while its side shows.
const SPOTIFY_EVERY: Duration = Duration::from_secs(5);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Radio,
    Spotify,
}

/// The player's own state: unfolded or not, which side, the search, and
/// Spotify's volume while its slider is dragged.
#[derive(Debug, Default)]
pub struct PlayerUi {
    pub open: bool,
    pub tab: Tab,
    search: String,
    spotify_volume: Option<f32>,
}

#[derive(Clone, Debug)]
pub enum Event {
    Fold,
    Tab(Tab),
    Search(String),
    /// A station, by its id.
    Play(String),
    /// The last station again, from the folded line.
    Resume,
    Stop,
    Volume(f32),
    Star(String),
    Retry,
    Spotify(SpotifyCommand),
    SpotifyVolume(f32),
    SpotifyVolumeSet,
    Poll,
}

/// Whether the player shows: off unless turned on, with Discord linked.
pub fn shown(cx: Ctx<'_>) -> bool {
    cx.layout.prefs.mini_player.unwrap_or(false) && cx.state.discord_linked
}

fn music(app: &mut App, command: MusicCommand) {
    app.client.dispatch(Action::Music(command));
}

/// Asks for what the side now showing needs, once.
fn fetch(app: &mut App) {
    let state = app.client.state();
    match app.player_ui.tab {
        Tab::Radio if state.music.stations.is_empty() && !state.music.listing => {
            music(app, MusicCommand::Stations)
        }
        Tab::Spotify => music(app, MusicCommand::Spotify(SpotifyCommand::Now)),
        Tab::Radio => {}
    }
}

fn play(app: &mut App, station: Station) {
    let volume = app.layout.prefs.radio_volume.unwrap_or(0.7);
    music(app, MusicCommand::Volume(volume));
    crate::layout::store(app.client.root(), "radio_last", &station);
    app.layout.prefs.radio_last = Some(station.clone());
    music(
        app,
        MusicCommand::Play {
            station,
            speakers: None,
            volume,
        },
    );
}

pub fn update(app: &mut App, event: Event) -> Task<Message> {
    let ui = &mut app.player_ui;
    match event {
        Event::Fold => {
            ui.open = !ui.open;
            if ui.open {
                fetch(app);
            }
        }
        Event::Tab(tab) => {
            ui.tab = tab;
            ui.open = true;
            fetch(app);
        }
        Event::Search(search) => ui.search = search,
        Event::Play(id) => {
            let station = app
                .client
                .state()
                .music
                .stations
                .iter()
                .find(|station| station.id == id)
                .cloned();
            if let Some(station) = station {
                play(app, station);
            }
        }
        Event::Resume => {
            if let Some(station) = app.layout.prefs.radio_last.clone() {
                play(app, station);
            } else {
                ui.open = true;
                fetch(app);
            }
        }
        Event::Stop => music(app, MusicCommand::Stop),
        Event::Volume(volume) => {
            app.layout.prefs.radio_volume = Some(volume);
            crate::layout::store(app.client.root(), "radio_volume", volume);
            music(app, MusicCommand::Volume(volume));
        }
        Event::Star(id) => {
            let stars = &mut app.layout.prefs.radio_stars;
            if let Some(at) = stars.iter().position(|star| *star == id) {
                stars.remove(at);
            } else {
                stars.push(id);
            }
            let stars = stars.clone();
            crate::layout::store(app.client.root(), "radio_stars", &stars);
        }
        Event::Retry => music(app, MusicCommand::Stations),
        Event::Spotify(command) => music(app, MusicCommand::Spotify(command)),
        Event::SpotifyVolume(volume) => ui.spotify_volume = Some(volume),
        Event::SpotifyVolumeSet => {
            if let Some(volume) = ui.spotify_volume.take() {
                let percent = (volume * 100.0).round() as u8;
                music(app, MusicCommand::Spotify(SpotifyCommand::Volume(percent)));
            }
        }
        Event::Poll => music(app, MusicCommand::Spotify(SpotifyCommand::Now)),
    }
    Task::none()
}

/// Spotify is asked what plays every few seconds, only while its side shows.
pub fn subscription(app: &App) -> Option<iced::Subscription<Message>> {
    let ui = &app.player_ui;
    (ui.open && ui.tab == Tab::Spotify)
        .then(|| iced::time::every(SPOTIFY_EVERY).map(|_| Message::Player(Event::Poll)))
}

/// The player, when it shows.
pub fn view<'a>(cx: Ctx<'a>) -> Option<Element<'a, Message>> {
    if !shown(cx) {
        return None;
    }
    let theme = cx.look.theme;
    let ui = cx.player_ui;
    let mut body = column![folded(cx)].spacing(8);
    if ui.open {
        body = body.push(tabs(cx));
        body = body.push(match ui.tab {
            Tab::Radio => stations(cx),
            Tab::Spotify => spotify(cx),
        });
    }
    let ground = theme.raised;
    Some(
        container(
            container(body)
                .padding(if ui.open { [10, 10] } else { [6, 8] })
                .width(Length::Fill)
                .style(move |_| rounded(ground, 12)),
        )
        .padding(Padding::ZERO.left(8).right(8).bottom(6))
        .into(),
    )
}

/// The line that's always there: what plays, play or stop, and the fold.
fn folded<'a>(cx: Ctx<'a>) -> Element<'a, Message> {
    let theme = cx.look.theme;
    let ui = cx.player_ui;
    let music = &cx.state.music;
    let radio = &music.radio;
    let spotify_side = ui.tab == Tab::Spotify && radio.station.is_none();
    let (icon, title, under, playing) = if let Some(station) = &radio.station {
        let under = if let Some(error) = &radio.error {
            tr(error)
        } else if radio.loading {
            tr("Tuning in…")
        } else if radio.title.is_empty() {
            tr("Live")
        } else {
            radio.title.clone()
        };
        (
            Icon::Radio,
            station.name.clone(),
            under,
            radio.error.is_none(),
        )
    } else if spotify_side && let Some(now) = &music.spotify {
        (
            Icon::for_connection("spotify"),
            now["track"].as_str().unwrap_or_default().to_owned(),
            artists(now),
            now["playing"] == true,
        )
    } else {
        let under = match &cx.layout.prefs.radio_last {
            Some(station) => station.name.clone(),
            None => tr("Pick a station"),
        };
        (Icon::Radio, tr("Radio and Spotify"), under, false)
    };
    let toggle = if spotify_side && music.spotify.is_some() {
        Message::Player(Event::Spotify(if playing {
            SpotifyCommand::Pause
        } else {
            SpotifyCommand::Play
        }))
    } else if playing {
        Message::Player(Event::Stop)
    } else {
        Message::Player(Event::Resume)
    };
    let words = column![
        line(title, 13, theme.text, true),
        line(under, 11, theme.muted, false),
    ]
    .spacing(1)
    .width(Length::Fill);
    let opener = mouse_area(
        row![cx.look.glyph(icon, 18, theme.accent).boxed(18), words]
            .spacing(10)
            .align_y(Alignment::Center),
    )
    .on_press(Message::Player(Event::Fold))
    .interaction(iced::mouse::Interaction::Pointer);
    row![
        container(opener).width(Length::Fill),
        cx.look
            .icon_button(
                if playing { Icon::Pause } else { Icon::Play },
                if playing { "Stop" } else { "Play" },
                toggle,
            )
            .size(30.0, 16)
            .radius(15.0),
        cx.look
            .icon_button(
                if ui.open {
                    Icon::ChevronDown
                } else {
                    Icon::ChevronUp
                },
                if ui.open { "Fold" } else { "Unfold" },
                Message::Player(Event::Fold),
            )
            .size(26.0, 14),
    ]
    .spacing(4)
    .align_y(Alignment::Center)
    .into()
}

/// One line of text, cut where it runs out of room.
fn line<'a>(words: String, size: u16, color: iced::Color, bold: bool) -> Element<'a, Message> {
    container(
        iced::widget::Text::raw(words)
            .size(f32::from(size))
            .font(if bold { BOLD } else { iced::Font::DEFAULT })
            .color(color)
            .wrapping(iced::widget::text::Wrapping::None),
    )
    .width(Length::Fill)
    .clip(true)
    .into()
}

fn tr(words: &str) -> String {
    yapfast_iced_kit::i18n::tr(words).into_owned()
}

fn artists(now: &serde_json::Value) -> String {
    now["artists"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|artist| artist.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

/// The two sides, the one showing lit.
fn tabs<'a>(cx: Ctx<'a>) -> Element<'a, Message> {
    let theme = cx.look.theme;
    let ui = cx.player_ui;
    let tab = |tab: Tab, icon: Icon, words: &'static str| -> Element<'a, Message> {
        let on = ui.tab == tab;
        let ink = if on { theme.text } else { theme.secondary };
        let lit = theme.panel;
        button(
            row![
                cx.look
                    .glyph(icon, 14, if on { theme.accent } else { ink })
                    .boxed(14),
                text(words).size(12).color(ink),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .padding([5, 10])
        .width(Length::Fill)
        .style(move |_, status| button::Style {
            background: (on || matches!(status, button::Status::Hovered | button::Status::Pressed))
                .then(|| lit.into()),
            border: crate::style::round(8.0),
            ..button::Style::default()
        })
        .on_press(Message::Player(Event::Tab(tab)))
        .into()
    };
    row![
        tab(Tab::Radio, Icon::Radio, "Radio"),
        tab(Tab::Spotify, Icon::for_connection("spotify"), "Spotify"),
    ]
    .spacing(4)
    .into()
}

/// Spain's stations: the search, the list, starred first, and the volume.
fn stations<'a>(cx: Ctx<'a>) -> Element<'a, Message> {
    let theme = cx.look.theme;
    let music = &cx.state.music;
    let stars = &cx.layout.prefs.radio_stars;
    if let Some(error) = &music.stations_error {
        return column![
            text(error.as_str()).size(12).color(theme.danger),
            action(
                theme,
                "Try again",
                Kind::Ghost,
                Some(Message::Player(Event::Retry))
            ),
        ]
        .spacing(6)
        .into();
    }
    if music.stations.is_empty() {
        return text("Loading stations…").size(12).color(theme.muted).into();
    }
    let search = cx.player_ui.search.trim().to_lowercase();
    let mut shown: Vec<&Station> = music
        .stations
        .iter()
        .filter(|station| {
            search.is_empty()
                || station.name.to_lowercase().contains(&search)
                || station.tags.to_lowercase().contains(&search)
        })
        .collect();
    // Starred first, each group as Radio Browser ranks it.
    shown.sort_by_key(|station| !stars.contains(&station.id));
    let playing = music
        .radio
        .station
        .as_ref()
        .map(|station| station.id.as_str());
    let mut list = column![].spacing(2);
    for station in shown.iter().take(120) {
        list = list.push(station_line(cx, station, stars, playing));
    }
    if shown.is_empty() {
        list = list.push(
            container(text("No station by that name.").size(12).color(theme.muted))
                .padding([8, 10]),
        );
    }
    let volume = cx.layout.prefs.radio_volume.unwrap_or(0.7);
    let ground = theme.panel;
    column![
        field(
            theme,
            SEARCH,
            "Search stations",
            &cx.player_ui.search,
            false,
            true
        )
        .on_input(|search| Message::Player(Event::Search(search))),
        container(scrollable(container(list).padding([4, 4])).height(Length::Fixed(230.0)))
            .style(move |_| rounded(ground, 10)),
        volume_row(
            cx,
            volume,
            |volume| Message::Player(Event::Volume(volume)),
            None
        ),
    ]
    .spacing(8)
    .into()
}

/// One station: its star, its name and kind, and a mark while it plays.
fn station_line<'a>(
    cx: Ctx<'a>,
    station: &'a Station,
    stars: &[String],
    playing: Option<&str>,
) -> Element<'a, Message> {
    let theme = cx.look.theme;
    let starred = stars.contains(&station.id);
    let on = playing == Some(station.id.as_str());
    let star = cx
        .look
        .icon_button(
            if starred {
                Icon::StarFilled
            } else {
                Icon::Star
            },
            if starred { "Unstar" } else { "Star" },
            Message::Player(Event::Star(station.id.clone())),
        )
        .size(24.0, 14)
        .ink(if starred { theme.accent } else { theme.muted });
    let mut words = column![line(
        station.name.clone(),
        13,
        if on { theme.accent } else { theme.text },
        on
    )];
    if !station.tags.is_empty() {
        words = words.push(line(station.tags.clone(), 11, theme.muted, false));
    }
    let mut face = row![words.width(Length::Fill)]
        .spacing(6)
        .align_y(Alignment::Center);
    if on {
        face = face.push(cx.look.glyph(Icon::Volume, 14, theme.accent).boxed(14));
    }
    let hover = theme.raised;
    row![
        star,
        button(face)
            .width(Length::Fill)
            .padding([5, 8])
            .style(move |_, status| button::Style {
                background: (on
                    || matches!(status, button::Status::Hovered | button::Status::Pressed))
                .then(|| hover.into()),
                border: crate::style::round(8.0),
                ..button::Style::default()
            })
            .on_press(Message::Player(Event::Play(station.id.clone()))),
    ]
    .spacing(2)
    .align_y(Alignment::Center)
    .into()
}

/// A volume slider with its speaker.
fn volume_row<'a>(
    cx: Ctx<'a>,
    volume: f32,
    change: impl Fn(f32) -> Message + 'a,
    release: Option<Message>,
) -> Element<'a, Message> {
    let theme = cx.look.theme;
    let (fill, rest, knob) = (theme.accent, theme.panel, theme.text);
    let mut slider = iced::widget::slider(0.0..=1.0, volume, change)
        .step(0.01_f32)
        .style(move |_, _| iced::widget::slider::Style {
            rail: iced::widget::slider::Rail {
                backgrounds: (fill.into(), rest.into()),
                width: 4.0,
                border: crate::style::round(2.0),
            },
            handle: iced::widget::slider::Handle {
                shape: iced::widget::slider::HandleShape::Circle { radius: 6.0 },
                background: knob.into(),
                border_width: 0.0,
                border_color: iced::Color::TRANSPARENT,
            },
        });
    if let Some(release) = release {
        slider = slider.on_release(release);
    }
    row![
        cx.look
            .glyph(
                if volume == 0.0 {
                    Icon::VolumeOff
                } else {
                    Icon::Volume
                },
                14,
                theme.secondary
            )
            .boxed(14),
        slider,
        text(format!("{:.0}%", volume * 100.0))
            .size(11)
            .color(theme.muted)
            .width(34),
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .into()
}

/// Spotify's side: what plays and its controls, or why it can't be.
fn spotify<'a>(cx: Ctx<'a>) -> Element<'a, Message> {
    let theme = cx.look.theme;
    let music = &cx.state.music;
    let Some(now) = &music.spotify else {
        let why = music
            .spotify_error
            .clone()
            .unwrap_or_else(|| "Nothing plays on Spotify right now.".to_owned());
        return column![
            text(tr(&why)).size(12).color(theme.secondary),
            text("Spotify plays on your phone or computer; from here you control it.")
                .size(11)
                .color(theme.muted),
        ]
        .spacing(4)
        .into();
    };
    let playing = now["playing"] == true;
    let shuffle = now["shuffle"] == true;
    let repeat = now["repeat"].as_str().unwrap_or("off").to_owned();
    let position = now["position_ms"].as_u64().unwrap_or(0);
    let duration = now["duration_ms"].as_u64().unwrap_or(0);
    let fraction = if duration > 0 {
        (position as f32 / duration as f32).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let (fill, rest) = (theme.accent, theme.panel);
    let bar = iced::widget::progress_bar(0.0..=1.0, fraction)
        .girth(4.0)
        .style(move |_| iced::widget::progress_bar::Style {
            background: rest.into(),
            bar: fill.into(),
            border: crate::style::round(2.0),
        });
    let control = |icon: Icon, label: &'static str, command: SpotifyCommand, lit: bool| {
        cx.look
            .icon_button(icon, label, Message::Player(Event::Spotify(command)))
            .size(30.0, 16)
            .ink(if lit { theme.accent } else { theme.secondary })
    };
    let next_repeat = match repeat.as_str() {
        "off" => "context",
        "context" => "track",
        _ => "off",
    };
    let controls = row![
        Space::new().width(Length::Fill),
        control(
            Icon::Shuffle,
            "Shuffle",
            SpotifyCommand::Shuffle(!shuffle),
            shuffle
        ),
        control(Icon::SkipBack, "Previous", SpotifyCommand::Previous, false),
        cx.look
            .icon_button(
                if playing { Icon::Pause } else { Icon::Play },
                if playing { "Pause" } else { "Play" },
                Message::Player(Event::Spotify(if playing {
                    SpotifyCommand::Pause
                } else {
                    SpotifyCommand::Play
                })),
            )
            .size(38.0, 20)
            .radius(19.0)
            .fill(theme.accent)
            .ink(theme.panel),
        control(Icon::SkipForward, "Next", SpotifyCommand::Next, false),
        control(
            if repeat == "track" {
                Icon::RepeatOne
            } else {
                Icon::Repeat
            },
            "Repeat",
            SpotifyCommand::Repeat(next_repeat.into()),
            repeat != "off"
        ),
        Space::new().width(Length::Fill),
    ]
    .spacing(6)
    .align_y(Alignment::Center);
    let volume = cx
        .player_ui
        .spotify_volume
        .unwrap_or_else(|| now["volume"].as_f64().unwrap_or(50.0) as f32 / 100.0);
    // The folded line names the song, unless a station plays there.
    let mut side = column![].spacing(2);
    if music.radio.station.is_some() {
        side = side
            .push(line(
                now["track"].as_str().unwrap_or_default().to_owned(),
                14,
                theme.text,
                true,
            ))
            .push(line(artists(now), 12, theme.secondary, false));
    }
    if let Some(device) = now["device"].as_str() {
        side = side.push(line(
            format!("{} {device}", tr("Playing on")),
            11,
            theme.muted,
            false,
        ));
    }
    side = side
        .push(Space::new().height(4))
        .push(bar)
        .push(row![
            text(clock(position)).size(10).color(theme.muted),
            Space::new().width(Length::Fill),
            text(clock(duration)).size(10).color(theme.muted),
        ])
        .push(controls)
        .push(volume_row(
            cx,
            volume,
            |volume| Message::Player(Event::SpotifyVolume(volume)),
            Some(Message::Player(Event::SpotifyVolumeSet)),
        ));
    if let Some(error) = &music.spotify_error {
        side = side.push(text(tr(error)).size(11).color(theme.danger));
    }
    side.into()
}

/// Milliseconds as minutes and seconds.
fn clock(ms: u64) -> String {
    let seconds = ms / 1000;
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_read_as_minutes_and_seconds() {
        assert_eq!(clock(0), "0:00");
        assert_eq!(clock(61_500), "1:01");
        assert_eq!(clock(3_600_000), "60:00");
    }
}
