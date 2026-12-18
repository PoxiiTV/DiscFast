//! DiscFast+'s scheduled messages: a draft kept to go at a chosen time, in
//! its Discord room, whether or not it's open then. They're kept across
//! starts by the adapter; one due while DiscFast was closed goes as it
//! opens. Discord has no scheduling of its own, so DiscFast must be running
//! (in the tray is enough) when one is due.

use serde::{Deserialize, Serialize};

use super::*;

/// How often a scheduled message is tried before it is given up.
const MOST_TRIES: u32 = 5;
/// How long after a failed try it is tried again.
const RETRY_MS: u64 = 60_000;

/// A message waiting for its time.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Scheduled {
    pub id: String,
    pub room: String,
    /// Where it goes, as the composer names it: `#general`, `@Sam`.
    pub place: String,
    /// What it says, as Discord takes it: mentions and emoji in their
    /// markup.
    pub body: String,
    /// When it goes, in Unix milliseconds.
    pub at: u64,
    #[serde(default)]
    pub tries: u32,
    /// Sent to Discord, waiting for its answer.
    #[serde(skip)]
    pub sending: bool,
}

impl AppState {
    /// The messages scheduled in `room`, the soonest first.
    pub fn scheduled_in(&self, room: &str) -> Vec<&Scheduled> {
        let mut here: Vec<&Scheduled> = self
            .scheduled
            .iter()
            .filter(|scheduled| scheduled.room == room)
            .collect();
        here.sort_by_key(|scheduled| scheduled.at);
        here
    }

    /// The open room takes scheduled messages: a Discord room this account
    /// can write in.
    pub fn can_schedule(&self) -> bool {
        self.can_write()
            && !self.preview
            && self
                .selected
                .as_deref()
                .is_some_and(|room| Network::of(room) == Network::Discord)
    }
}

impl Application {
    /// Keeps the open room's draft to go at `at`, and empties the composer.
    pub(super) fn schedule(&mut self, at: u64) -> Vec<Effect> {
        let Some(room) = self.state.selected.clone() else {
            return vec![];
        };
        if !self.state.can_schedule() {
            return vec![];
        }
        let draft = self.state.drafts.get(&room).cloned().unwrap_or_default();
        let text = draft.trim();
        if text.is_empty() {
            self.state.notice = Some("Write the message first, then schedule it.".into());
            return vec![];
        }
        if at <= crate::clock::now_ms() {
            self.state.notice = Some("Choose a time that hasn't passed.".into());
            return vec![];
        }
        let body = self.outgoing_body(&room, text, Vec::new());
        if body.chars().count() > 2000 {
            self.state.notice = Some("A scheduled message can be up to 2000 characters.".into());
            return vec![];
        }
        let place = self
            .state
            .selected_room()
            .map(|chosen| self.state.destination(chosen))
            .unwrap_or_default();
        self.state.scheduled.push(Scheduled {
            id: uuid::Uuid::new_v4().to_string(),
            room: room.clone(),
            place,
            body,
            at,
            tries: 0,
            sending: false,
        });
        self.state.drafts.remove(&room);
        self.state.notice = None;
        vec![]
    }

    /// Lets a scheduled message go without sending it.
    pub(super) fn unschedule(&mut self, id: &str) -> Vec<Effect> {
        self.state.scheduled.retain(|scheduled| scheduled.id != id);
        vec![]
    }

    /// Sends every scheduled message whose time has come.
    pub(super) fn send_due(&mut self) -> Vec<Effect> {
        if self.state.preview {
            return vec![];
        }
        let now = crate::clock::now_ms();
        self.state
            .scheduled
            .iter_mut()
            .filter(|scheduled| !scheduled.sending && scheduled.at <= now)
            .map(|scheduled| {
                scheduled.sending = true;
                scheduled.tries += 1;
                Effect::Backend(Command::Discord(DiscordCommand::SendScheduled {
                    id: scheduled.id.clone(),
                    room: scheduled.room.clone(),
                    body: scheduled.body.clone(),
                }))
            })
            .collect()
    }

    /// Discord took a scheduled message, or refused it: tried again a
    /// minute later, up to [`MOST_TRIES`].
    pub(super) fn scheduled_sent(&mut self, id: &str, result: Result<(), String>) {
        let Some(index) = self
            .state
            .scheduled
            .iter()
            .position(|scheduled| scheduled.id == id)
        else {
            return;
        };
        match result {
            Ok(()) => {
                self.state.scheduled.remove(index);
            }
            Err(error) => {
                let scheduled = &mut self.state.scheduled[index];
                if scheduled.tries >= MOST_TRIES {
                    let place = scheduled.place.clone();
                    self.state.scheduled.remove(index);
                    self.state.notice = Some(format!(
                        "A scheduled message to {place} couldn't be sent: {error}"
                    ));
                } else {
                    scheduled.sending = false;
                    scheduled.at = crate::clock::now_ms() + RETRY_MS;
                }
            }
        }
    }

    /// The scheduled messages, for an adapter to keep across starts.
    pub fn scheduled(&self) -> &[Scheduled] {
        &self.state.scheduled
    }

    /// Restores what [`Self::scheduled`] kept.
    pub fn remember_scheduled(&mut self, scheduled: Vec<Scheduled>) {
        for kept in scheduled {
            if !self.state.scheduled.iter().any(|known| known.id == kept.id) {
                self.state.scheduled.push(kept);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wait_is_kept_as_written() {
        let kept = Scheduled {
            id: "1".into(),
            room: "discord:1:2".into(),
            place: "#general".into(),
            body: "hola".into(),
            at: 5,
            tries: 1,
            sending: true,
        };
        let read: Scheduled =
            serde_json::from_str(&serde_json::to_string(&kept).expect("written")).expect("read");
        assert_eq!(
            read,
            Scheduled {
                sending: false,
                ..kept
            },
            "a send under way isn't kept"
        );
    }
}
