//! DiscFast+'s friend alerts, off unless turned on: a notification when a
//! friend comes online or starts playing a game. What each friend was doing
//! is remembered from one look to the next; the first minute after the
//! friends list first fills says nothing, while Discord sends everyone's
//! presence at once.

use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

use yapfast_core::chat::{ActivityKind, Alert, Friend, Presence};

use crate::app::App;

/// How long after the friends first show their changes don't alert; the
/// tests don't wait.
#[cfg(not(test))]
const SETTLING: Duration = Duration::from_secs(60);
#[cfg(test)]
const SETTLING: Duration = Duration::ZERO;

/// Each friend's last online state and game, and since when they're known.
#[derive(Debug, Default)]
pub struct Seen {
    known: HashMap<String, (bool, Option<String>)>,
    since: Option<Instant>,
}

fn game(friend: &Friend) -> Option<String> {
    friend
        .activities
        .iter()
        .find(|activity| activity.kind == ActivityKind::Playing)
        .map(|activity| activity.name.to_string())
}

fn online(friend: &Friend) -> bool {
    friend
        .presence
        .is_some_and(|presence| presence != Presence::Offline)
}

/// The alerts due since the last look, if friend alerts are on.
pub fn due(app: &mut App) -> Vec<Alert> {
    if !app.layout.prefs.friend_alerts.unwrap_or(false) {
        app.friends_seen = Seen::default();
        return Vec::new();
    }
    let state = app.client.state();
    if state.friends.is_empty() {
        return Vec::new();
    }
    let seen = &mut app.friends_seen;
    let since = *seen.since.get_or_insert_with(Instant::now);
    let settled = since.elapsed() >= SETTLING;
    let mut alerts = Vec::new();
    let mut now = HashMap::with_capacity(state.friends.len());
    for friend in &state.friends {
        let (on, playing) = (online(friend), game(friend));
        if settled && let Some((was_on, was_playing)) = seen.known.get(&friend.id) {
            let said = if let Some(game) = playing
                .as_ref()
                .filter(|game| was_playing.as_ref() != Some(*game))
            {
                Some(yapfast_iced_kit::i18n::tr(&format!("Playing {game}")).into_owned())
            } else if on && !was_on {
                Some(yapfast_iced_kit::i18n::tr("Is online").into_owned())
            } else {
                None
            };
            if let Some(body) = said {
                // A click opens their DM, if there is one.
                let room = state
                    .rooms
                    .iter()
                    .find(|room| room.direct && room.person.as_deref() == Some(friend.id.as_str()))
                    .map_or_else(String::new, |room| room.id.clone());
                alerts.push(Alert {
                    room,
                    title: friend.name.clone(),
                    body,
                    picture: None,
                    call: false,
                    mention: false,
                    quiet: true,
                    volume: None,
                    plugin: None,
                });
            }
        }
        now.insert(friend.id.clone(), (on, playing));
    }
    seen.known = now;
    alerts
}
