//! DiscFast's remote control, the controlling side: pairing with an agent
//! (`yapfast_discord::remote::agent`), sending it requests and taking in
//! its replies, all sealed, through the DM with its bot. [`Link`] does the
//! talking for the Discord connection; [`RemoteView`] is what the window
//! shows of it.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use tokio::sync::mpsc::UnboundedSender;
use yapfast_discord::{
    remote::{self, Entry, Gathering, Offer, PAIRING, Paired, Recent, Reply, Request, Session},
    service::Discord,
};

use crate::chat::Event;

/// The most lines of one conversation kept in the window.
const KEPT: usize = 1_000;

/// What the window asks of the remote control.
#[derive(Clone, Debug, PartialEq)]
pub enum RemoteCommand {
    /// Pair with the agent showing this code.
    Pair(String),
    Unpair,
    Send(Request),
}

/// What the remote control tells the window.
#[derive(Clone, Debug, PartialEq)]
pub enum RemoteEvent {
    Paired,
    Failed(String),
    Unpaired,
    Reply(Reply),
}

/// What the window shows of the remote control.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RemoteView {
    pub paired: bool,
    /// A pairing on its way.
    pub pairing: bool,
    /// What went wrong last.
    pub problem: Option<String>,
    pub computer: String,
    pub folders: Vec<String>,
    pub sessions: Vec<Session>,
    pub histories: HashMap<String, Vec<Entry>>,
    /// When the agent was last heard from, in Unix milliseconds.
    pub heard: Option<u64>,
    /// The computer's own recent Claude Code sessions, as Recent asked.
    pub recent: Vec<Recent>,
    /// The folder last browsed and the folders inside it.
    pub browsed: Option<(String, Vec<String>)>,
    /// The sessions whose conversation goes further back than shown.
    pub more: std::collections::HashSet<String>,
    /// What changed in each session's folder, as Changes asked.
    pub changes: HashMap<String, String>,
}

impl RemoteView {
    pub fn apply(&mut self, event: RemoteEvent) {
        match event {
            RemoteEvent::Paired => {
                self.paired = true;
                self.pairing = false;
                self.problem = None;
            }
            RemoteEvent::Failed(why) => {
                self.pairing = false;
                self.problem = Some(why);
            }
            RemoteEvent::Unpaired => *self = RemoteView::default(),
            RemoteEvent::Reply(reply) => {
                self.heard = Some(remote::now_ms());
                self.take(reply);
            }
        }
    }

    fn take(&mut self, reply: Reply) {
        match reply {
            Reply::State {
                computer,
                folders,
                sessions,
            } => {
                self.computer = computer;
                self.folders = folders;
                self.sessions = sessions;
                self.problem = None;
            }
            Reply::Session { session } => {
                match self
                    .sessions
                    .iter_mut()
                    .find(|found| found.id == session.id)
                {
                    Some(found) => *found = session,
                    None => self.sessions.push(session),
                }
            }
            Reply::Entries { session, entries } => {
                let lines = self.histories.entry(session.clone()).or_default();
                lines.extend(entries);
                let over = lines.len().saturating_sub(KEPT);
                if over > 0 {
                    lines.drain(..over);
                    self.more.insert(session);
                }
            }
            Reply::History {
                session,
                entries,
                older,
                more,
            } => {
                if older {
                    let lines = self.histories.entry(session.clone()).or_default();
                    lines.splice(0..0, entries);
                } else {
                    self.histories.insert(session.clone(), entries);
                }
                if more {
                    self.more.insert(session);
                } else {
                    self.more.remove(&session);
                }
            }
            Reply::Changes { session, text } => {
                self.changes.insert(session, text);
            }
            Reply::Gone { session } => {
                self.sessions.retain(|found| found.id != session);
                self.histories.remove(&session);
                self.more.remove(&session);
                self.changes.remove(&session);
            }
            Reply::Recent { sessions } => self.recent = sessions,
            Reply::Folder { path, folders } => self.browsed = Some((path, folders)),
            Reply::Problem { text } => self.problem = Some(text),
        }
    }
}

/// A pairing under way: the bot, its DM and the offer sent.
struct Pairing {
    bot: String,
    channel: String,
    offer: Offer,
}

/// The remote control's half of the Discord connection.
#[derive(Default)]
pub struct Link {
    paired: Arc<Mutex<Option<Paired>>>,
    pairing: Arc<Mutex<Option<Pairing>>>,
    listening: bool,
}

fn guard<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl Link {
    /// Starts listening to the remote control's DM, once, and says whether
    /// this device is paired already.
    pub fn listen(&mut self, events: &UnboundedSender<Event>) {
        if self.listening {
            return;
        }
        self.listening = true;
        let kept: Option<Paired> = yapfast_discord::token::discfast_secret(PAIRING)
            .ok()
            .flatten()
            .and_then(|text| serde_json::from_str(&text).ok());
        if let Some(kept) = &kept {
            remote::set_channel(Some(kept.channel.clone()));
            let _ = events.send(Event::Remote(RemoteEvent::Paired));
        }
        *guard(&self.paired) = kept;
        let (paired, pairing, events) = (self.paired.clone(), self.pairing.clone(), events.clone());
        tokio::spawn(async move {
            let mut inbox = remote::inbox();
            let mut gathering = Gathering::default();
            loop {
                let text = match inbox.recv().await {
                    Ok(text) => text,
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(_) => return,
                };
                if text.starts_with("DFR1:A:") {
                    let Some(waiting) = guard(&pairing).take() else {
                        continue;
                    };
                    let Some(key) = waiting.offer.accept(&text) else {
                        let _ = events.send(Event::Remote(RemoteEvent::Failed(
                            "The agent's answer didn't match the code.".into(),
                        )));
                        continue;
                    };
                    let made = Paired::new(waiting.bot, waiting.channel, key);
                    let stored = serde_json::to_string(&made).unwrap_or_default();
                    if yapfast_discord::token::set_discfast_secret(PAIRING, Some(&stored)).is_err()
                    {
                        let _ = events.send(Event::Remote(RemoteEvent::Failed(
                            "The pairing couldn't be saved.".into(),
                        )));
                        continue;
                    }
                    *guard(&paired) = Some(made);
                    let _ = events.send(Event::Remote(RemoteEvent::Paired));
                    continue;
                }
                let Some(current) = guard(&paired).clone() else {
                    continue;
                };
                if let Some(reply) = gathering.take::<Reply>(&current, &text) {
                    let _ = events.send(Event::Remote(RemoteEvent::Reply(reply)));
                }
            }
        });
    }

    pub fn command(
        &mut self,
        discord: &Discord,
        command: RemoteCommand,
        events: &UnboundedSender<Event>,
    ) {
        self.listen(events);
        let events = events.clone();
        match command {
            RemoteCommand::Pair(code) => {
                let Some((bot, digits)) = remote::read_code(&code) else {
                    let _ = events.send(Event::Remote(RemoteEvent::Failed(
                        "That isn't a pairing code. It looks like 123456789012345678-123456."
                            .into(),
                    )));
                    return;
                };
                let discord = discord.clone();
                let pairing = self.pairing.clone();
                tokio::spawn(async move {
                    let channel = match discord.remote_dm(&bot).await {
                        Ok(channel) => channel,
                        Err(error) => {
                            tracing::warn!(%error, "could not open the agent's DM");
                            let _ = events.send(Event::Remote(RemoteEvent::Failed(
                                "Couldn't reach the bot. Is it in a server with you?".into(),
                            )));
                            return;
                        }
                    };
                    remote::set_channel(Some(channel.clone()));
                    let (offer, message) = Offer::new(&digits);
                    *guard(&pairing) = Some(Pairing {
                        bot,
                        channel: channel.clone(),
                        offer,
                    });
                    if discord.remote_send(&channel, &message).await.is_err() {
                        let _ = events.send(Event::Remote(RemoteEvent::Failed(
                            "Couldn't send to the bot.".into(),
                        )));
                    }
                });
            }
            RemoteCommand::Unpair => {
                let _ = yapfast_discord::token::set_discfast_secret(PAIRING, None);
                *guard(&self.paired) = None;
                remote::set_channel(None);
                let _ = events.send(Event::Remote(RemoteEvent::Unpaired));
            }
            RemoteCommand::Send(request) => {
                let Some(current) = guard(&self.paired).clone() else {
                    return;
                };
                let discord = discord.clone();
                tokio::spawn(async move {
                    for message in current.seal(&request) {
                        if discord
                            .remote_send(&current.channel, &message)
                            .await
                            .is_err()
                        {
                            let _ = events.send(Event::Remote(RemoteEvent::Failed(
                                "Couldn't reach the agent. Check your connection.".into(),
                            )));
                            return;
                        }
                        tokio::time::sleep(std::time::Duration::from_millis(600)).await;
                    }
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use yapfast_discord::remote::{Mode, Status};

    #[test]
    fn replies_fill_the_view() {
        let mut view = RemoteView::default();
        view.apply(RemoteEvent::Paired);
        let session = Session {
            id: "s1".into(),
            name: "DiscFast".into(),
            folder: "F:/Disscord2".into(),
            mode: Mode::Edit,
            status: Status::Working,
            ..Session::default()
        };
        view.apply(RemoteEvent::Reply(Reply::State {
            computer: "PC casa".into(),
            folders: vec!["F:/".into()],
            sessions: vec![session.clone()],
        }));
        view.apply(RemoteEvent::Reply(Reply::Entries {
            session: "s1".into(),
            entries: vec![Entry::Text {
                text: "Hecho".into(),
            }],
        }));
        assert!(view.paired);
        assert_eq!(view.computer, "PC casa");
        assert_eq!(view.histories["s1"].len(), 1);
        // Older lines go before those shown.
        let text = |text: &str| Entry::Text { text: text.into() };
        view.apply(RemoteEvent::Reply(Reply::History {
            session: "s1".into(),
            entries: vec![text("3"), text("4")],
            older: false,
            more: true,
        }));
        view.apply(RemoteEvent::Reply(Reply::History {
            session: "s1".into(),
            entries: vec![text("1"), text("2")],
            older: true,
            more: false,
        }));
        assert_eq!(
            view.histories["s1"],
            vec![text("1"), text("2"), text("3"), text("4")]
        );
        assert!(!view.more.contains("s1"));
        view.apply(RemoteEvent::Reply(Reply::Gone {
            session: "s1".into(),
        }));
        assert!(view.sessions.is_empty());
        view.apply(RemoteEvent::Unpaired);
        assert_eq!(view, RemoteView::default());
    }
}
