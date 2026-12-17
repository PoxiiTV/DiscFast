//! DiscFast's remote control: a DiscFast anywhere drives Claude Code
//! sessions on the person's home computer, where `discfast --agent` runs a
//! Discord bot of their own ([`agent`]). The two talk in the DM between the
//! person's account and that bot, and nothing they say can be read there:
//!
//! - **Pairing.** The agent shows a code: the bot's id and six digits. The
//!   DiscFast it's typed into sends its X25519 key with an HMAC of it under
//!   the digits; the agent, knowing them, answers with its own the same way.
//!   Both then hold one key that Discord, which sees only the public halves,
//!   can't work out, and a forger would have to guess the digits at once.
//! - **Messages.** Each request and reply is JSON sealed with AES-256-GCM
//!   under that key, carrying when it was made so an old one sent again is
//!   refused, and goes as one or more `DFR1:M:` messages, split to fit
//!   Discord's 2,000 characters.

pub mod agent;

use std::collections::HashMap;

use aes_gcm::{Aes256Gcm, KeyInit, Nonce, aead::Aead};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as B64};
use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use x25519_dalek::{PublicKey, StaticSecret};

/// What starts every message of the remote control.
pub const TAG: &str = "DFR1:";
/// The most of a sealed message one Discord message carries.
const PART: usize = 1_900;
/// How old a sealed message may be and still be acted on, in milliseconds.
const FRESH_MS: u64 = 10 * 60 * 1000;

/// The names the two halves keep in the credential store.
pub const AGENT_TOKEN: &str = "discfast-agent-token";
pub const AGENT_PAIRING: &str = "discfast-agent-pairing";
pub const PAIRING: &str = "discfast-remote";

// ---------------------------------------------------------------- protocol

/// How freely a session's Claude Code may act, as `--permission-mode` says.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    /// It reads and plans, and changes nothing.
    Plan,
    /// It asks before editing a file or running a command.
    Ask,
    /// It edits files; commands it wants to run are asked for.
    #[default]
    Edit,
    /// Everything, without asking.
    Full,
}

impl Mode {
    pub fn flag(self) -> &'static str {
        match self {
            Mode::Plan => "plan",
            Mode::Ask => "default",
            Mode::Edit => "acceptEdits",
            Mode::Full => "bypassPermissions",
        }
    }
}

/// Where a session is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    /// Waiting for what to do next.
    #[default]
    Idle,
    /// Claude Code is at work.
    Working,
    /// It waits for something to be allowed.
    Blocked,
    /// Stopped by hand.
    Stopped,
    /// Its last run failed.
    Failed,
}

/// Something Claude Code asks to do and waits to be allowed: the tool, what
/// on, and the whole of it (the command, or the change to a file).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Ask {
    pub id: String,
    pub tool: String,
    pub detail: String,
    #[serde(default)]
    pub body: String,
}

/// One step of the task list Claude Code keeps while it works.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Todo {
    pub text: String,
    /// `pending`, `in_progress` or `completed`.
    pub state: String,
}

/// A session as the agent keeps it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Session {
    pub id: String,
    pub name: String,
    pub folder: String,
    pub mode: Mode,
    pub status: Status,
    /// When it last changed, in Unix milliseconds.
    pub updated: u64,
    /// Claude Code's own id for it, once it has run.
    #[serde(default)]
    pub claude: Option<String>,
    /// The model asked for, when not Claude Code's own choice.
    #[serde(default)]
    pub model: Option<String>,
    /// What it waits to be allowed.
    #[serde(default)]
    pub asks: Vec<Ask>,
    /// Its task list, as it last wrote it.
    #[serde(default)]
    pub todos: Vec<Todo>,
    /// The tool it's using now, and what on.
    #[serde(default)]
    pub doing: Option<String>,
    /// How much of its context its conversation takes, in tokens.
    #[serde(default)]
    pub context: u64,
    /// Its Claude Code is running, ready for the next instruction.
    #[serde(default)]
    pub live: bool,
    /// Someone at the computer itself is using it in a terminal.
    #[serde(default)]
    pub at_home: bool,
}

/// A Claude Code session started on the computer itself, which the panel
/// can take up: its id, folder, first instruction and when it last
/// changed, in Unix milliseconds.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Recent {
    pub claude: String,
    pub folder: String,
    pub first: String,
    pub updated: u64,
}

/// One line of a session's conversation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum Entry {
    /// What the person asked.
    You { text: String },
    /// What Claude said.
    Text { text: String },
    /// A tool it used, what on, and the whole of it.
    Tool {
        #[serde(default)]
        id: String,
        name: String,
        detail: String,
        #[serde(default)]
        body: String,
    },
    /// What a tool gave back, by the tool's id.
    Output {
        id: String,
        text: String,
        #[serde(default)]
        failed: bool,
    },
    /// The run ended, and how long it took in seconds.
    Done { seconds: u64 },
    /// What happened beside the conversation: interrupted, a mode changed.
    Note { text: String },
    /// Something went wrong.
    Error { text: String },
}

/// What a DiscFast asks its agent.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum Request {
    /// The computer's name, its folders and its sessions.
    State,
    New {
        folder: String,
        name: String,
        mode: Mode,
    },
    /// An instruction, which goes in at once even while it works.
    Prompt {
        session: String,
        text: String,
    },
    /// Stops what it's doing, as Esc does, and keeps the session.
    Interrupt {
        session: String,
    },
    /// Ends its Claude Code; the next instruction starts it again.
    Stop {
        session: String,
    },
    /// Allows or refuses what it asked; `always` allows it for the rest of
    /// the session.
    Answer {
        session: String,
        ask: String,
        allow: bool,
        always: bool,
    },
    Mode {
        session: String,
        mode: Mode,
    },
    /// `None` for Claude Code's own choice.
    Model {
        session: String,
        model: Option<String>,
    },
    /// Its conversation, the latest lines past the `skip` latest.
    History {
        session: String,
        #[serde(default)]
        skip: u32,
    },
    Forget {
        session: String,
    },
    /// The computer's own recent Claude Code sessions in allowed folders.
    Recent,
    /// The folders inside an allowed folder, to start a session in one.
    Browse {
        path: String,
    },
    /// One of those taken up as a session of the panel's.
    Adopt {
        claude: String,
        folder: String,
        name: String,
    },
    /// What changed in its folder, as git sees it.
    Changes {
        session: String,
    },
}

/// What the agent tells its DiscFast.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum Reply {
    State {
        computer: String,
        folders: Vec<String>,
        sessions: Vec<Session>,
    },
    /// A session changed.
    Session {
        session: Session,
    },
    /// Lines added to a session's conversation.
    Entries {
        session: String,
        entries: Vec<Entry>,
    },
    /// Part of a session's conversation, as History asked: the latest, or
    /// with `older`, those before what's shown; `more` when there are more
    /// before these.
    History {
        session: String,
        entries: Vec<Entry>,
        #[serde(default)]
        older: bool,
        #[serde(default)]
        more: bool,
    },
    /// A session was forgotten.
    Gone {
        session: String,
    },
    /// What Recent asked.
    Recent {
        sessions: Vec<Recent>,
    },
    /// What Browse asked: the folders inside `path`, by name.
    Folder {
        path: String,
        folders: Vec<String>,
    },
    /// What Changes asked.
    Changes {
        session: String,
        text: String,
    },
    Problem {
        text: String,
    },
}

/// A request or reply with when it was made, as it's sealed.
#[derive(Serialize, Deserialize)]
struct Stamped<T> {
    at: u64,
    body: T,
}

pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_millis() as u64)
}

// ---------------------------------------------------------------- pairing

/// A pairing code as the agent shows it: the bot's id and six digits.
pub fn pairing_code(bot: &str, digits: &str) -> String {
    format!("{bot}-{digits}")
}

/// A pairing code read back: the bot's id and the digits.
pub fn read_code(code: &str) -> Option<(String, String)> {
    let (bot, digits) = code.trim().rsplit_once('-')?;
    let ok = !bot.is_empty()
        && bot.bytes().all(|b| b.is_ascii_digit())
        && digits.len() == 6
        && digits.bytes().all(|b| b.is_ascii_digit());
    ok.then(|| (bot.to_owned(), digits.to_owned()))
}

/// Six random digits.
pub fn new_digits() -> String {
    format!("{:06}", rand::random::<u32>() % 1_000_000)
}

fn proof(digits: &str, parts: &[&[u8]]) -> Vec<u8> {
    let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(digits.as_bytes()).expect("any key");
    for part in parts {
        mac.update(part);
    }
    mac.finalize().into_bytes().to_vec()
}

fn agree(secret: &StaticSecret, theirs: &PublicKey, ours: &PublicKey, offer: bool) -> [u8; 32] {
    let shared = secret.diffie_hellman(theirs);
    // The DiscFast's key first, then the agent's, whichever side works it out.
    let (first, second) = if offer {
        (ours, theirs)
    } else {
        (theirs, ours)
    };
    let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(shared.as_bytes()).expect("any key");
    mac.update(b"discfast remote v1");
    mac.update(first.as_bytes());
    mac.update(second.as_bytes());
    mac.finalize().into_bytes().into()
}

/// The DiscFast's half of a pairing: its secret, kept until the answer
/// comes, and the message that offers its key.
pub struct Offer {
    secret: StaticSecret,
    public: PublicKey,
    digits: String,
}

impl Offer {
    pub fn new(digits: &str) -> (Offer, String) {
        let secret = StaticSecret::from(rand::random::<[u8; 32]>());
        let public = PublicKey::from(&secret);
        let message = format!(
            "{TAG}P:{}:{}",
            B64.encode(public.as_bytes()),
            B64.encode(proof(digits, &[b"P", public.as_bytes()]))
        );
        (
            Offer {
                secret,
                public,
                digits: digits.to_owned(),
            },
            message,
        )
    }

    /// The key, from the agent's answer, if it proves it knew the digits.
    pub fn accept(&self, answer: &str) -> Option<[u8; 32]> {
        let rest = answer.strip_prefix(TAG)?.strip_prefix("A:")?;
        let (theirs, given) = rest.split_once(':')?;
        let theirs: [u8; 32] = B64.decode(theirs).ok()?.try_into().ok()?;
        let theirs = PublicKey::from(theirs);
        let wanted = proof(
            &self.digits,
            &[b"A", theirs.as_bytes(), self.public.as_bytes()],
        );
        if !same(&B64.decode(given).ok()?, &wanted) {
            return None;
        }
        Some(agree(&self.secret, &theirs, &self.public, true))
    }
}

/// The agent's half: an offer checked against its digits, its answer, and
/// the key.
pub fn answer(offer: &str, digits: &str) -> Option<(String, [u8; 32])> {
    let rest = offer.strip_prefix(TAG)?.strip_prefix("P:")?;
    let (theirs, given) = rest.split_once(':')?;
    let theirs: [u8; 32] = B64.decode(theirs).ok()?.try_into().ok()?;
    let theirs = PublicKey::from(theirs);
    if !same(
        &B64.decode(given).ok()?,
        &proof(digits, &[b"P", theirs.as_bytes()]),
    ) {
        return None;
    }
    let secret = StaticSecret::from(rand::random::<[u8; 32]>());
    let public = PublicKey::from(&secret);
    let message = format!(
        "{TAG}A:{}:{}",
        B64.encode(public.as_bytes()),
        B64.encode(proof(digits, &[b"A", public.as_bytes(), theirs.as_bytes()]))
    );
    Some((message, agree(&secret, &theirs, &public, false)))
}

/// Compared in full, whatever differs first.
fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0, |all, (x, y)| all | (x ^ y)) == 0
}

// ---------------------------------------------------------------- sealing

/// What a pairing leaves on each side: who the other is, the DM they talk
/// in, and the key.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Paired {
    /// The other side's Discord id: the bot's for a DiscFast, the person's
    /// for the agent.
    pub peer: String,
    pub channel: String,
    pub key: String,
}

impl Paired {
    pub fn new(peer: String, channel: String, key: [u8; 32]) -> Self {
        Paired {
            peer,
            channel,
            key: B64.encode(key),
        }
    }

    fn cipher(&self) -> Option<Aes256Gcm> {
        let key = B64.decode(&self.key).ok()?;
        Aes256Gcm::new_from_slice(&key).ok()
    }

    /// `body` sealed and cut into the messages that carry it.
    pub fn seal<T: Serialize>(&self, body: &T) -> Vec<String> {
        let Some(cipher) = self.cipher() else {
            return Vec::new();
        };
        let json = serde_json::to_vec(&Stamped { at: now_ms(), body }).unwrap_or_default();
        let plain = squeeze(&json);
        let nonce: [u8; 12] = rand::random();
        let Ok(sealed) = cipher.encrypt(Nonce::from_slice(&nonce), plain.as_slice()) else {
            return Vec::new();
        };
        let mut blob = nonce.to_vec();
        blob.extend(sealed);
        let text = B64.encode(blob);
        let id = rand::random::<u32>();
        let pieces: Vec<&str> = text
            .as_bytes()
            .chunks(PART)
            .map(|piece| std::str::from_utf8(piece).unwrap_or_default())
            .collect();
        let count = pieces.len();
        pieces
            .into_iter()
            .enumerate()
            .map(|(at, piece)| format!("{TAG}M:{id:x}:{at}:{count}:{piece}"))
            .collect()
    }

    /// A whole sealed message opened, if it's ours and no older than
    /// `max_age` milliseconds.
    fn open<T: for<'a> Deserialize<'a>>(&self, text: &str, max_age: u64) -> Option<T> {
        let blob = B64.decode(text).ok()?;
        if blob.len() < 12 {
            return None;
        }
        let (nonce, sealed) = blob.split_at(12);
        let plain = self
            .cipher()?
            .decrypt(Nonce::from_slice(nonce), sealed)
            .ok()?;
        let stamped: Stamped<T> = serde_json::from_slice(&unsqueeze(&plain)?).ok()?;
        if now_ms().abs_diff(stamped.at) > max_age {
            return None;
        }
        // Each sealed message is taken once: one sent again is refused.
        let nonce: [u8; 12] = nonce.try_into().ok()?;
        first_time(nonce, stamped.at).then_some(stamped.body)
    }
}

/// The sealed messages opened in the last day, by their nonce, which no two
/// share: a day is as long as one is opened.
static OPENED: std::sync::Mutex<Option<HashMap<[u8; 12], u64>>> = std::sync::Mutex::new(None);

/// Whether the message sealed with `nonce` at `at` wasn't opened before;
/// it's noted as opened.
fn first_time(nonce: [u8; 12], at: u64) -> bool {
    let mut opened = OPENED
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let opened = opened.get_or_insert_with(HashMap::new);
    if opened.len() > 4_096 {
        let day_ago = now_ms().saturating_sub(25 * 60 * 60 * 1000);
        opened.retain(|_, at| *at > day_ago);
    }
    opened.insert(nonce, at).is_none()
}

/// What marks a squeezed message: JSON itself starts with `{`.
const SQUEEZED: u8 = 1;

/// JSON squeezed with deflate, which a conversation's text shrinks to a
/// fraction of, so it takes fewer Discord messages.
fn squeeze(json: &[u8]) -> Vec<u8> {
    use std::io::Write;
    let mut out = vec![SQUEEZED];
    let mut encoder = flate2::write::DeflateEncoder::new(&mut out, flate2::Compression::default());
    if encoder.write_all(json).is_err() || encoder.finish().is_err() {
        return json.to_vec();
    }
    out
}

/// What [`squeeze`] made, or JSON as it came; at most 8 MB unsqueezed.
fn unsqueeze(plain: &[u8]) -> Option<Vec<u8>> {
    use std::io::Read;
    match plain.split_first() {
        Some((&SQUEEZED, rest)) => {
            let mut json = Vec::new();
            flate2::read::DeflateDecoder::new(rest)
                .take(8 << 20)
                .read_to_end(&mut json)
                .ok()?;
            Some(json)
        }
        _ => Some(plain.to_vec()),
    }
}

/// Sealed messages put back together from their parts, as they come.
pub struct Gathering {
    parts: HashMap<String, Vec<Option<String>>>,
    /// How old a message may be and still be opened, in milliseconds.
    max_age: u64,
}

impl Default for Gathering {
    fn default() -> Self {
        Self {
            parts: HashMap::new(),
            max_age: FRESH_MS,
        }
    }
}

impl Gathering {
    /// For messages that waited while the agent was off: up to a day old.
    /// Only messages it never read are given to it, by their Discord ids.
    pub fn late() -> Self {
        Self {
            max_age: 24 * 60 * 60 * 1000,
            ..Self::default()
        }
    }

    /// One Discord message taken in; the whole message it finishes, opened.
    pub fn take<T: for<'a> Deserialize<'a>>(
        &mut self,
        paired: &Paired,
        message: &str,
    ) -> Option<T> {
        let rest = message.strip_prefix(TAG)?.strip_prefix("M:")?;
        let mut fields = rest.splitn(4, ':');
        let (id, at, count, piece) = (
            fields.next()?,
            fields.next()?.parse::<usize>().ok()?,
            fields.next()?.parse::<usize>().ok()?,
            fields.next()?,
        );
        if count == 0 || at >= count || count > 64 {
            return None;
        }
        if count == 1 {
            return paired.open(piece, self.max_age);
        }
        // An unfinished one never grows past a few.
        if self.parts.len() > 16 {
            self.parts.clear();
        }
        let slots = self
            .parts
            .entry(id.to_owned())
            .or_insert_with(|| vec![None; count]);
        if slots.len() != count {
            return None;
        }
        slots[at] = Some(piece.to_owned());
        if slots.iter().any(Option::is_none) {
            return None;
        }
        let whole: String = self.parts.remove(id)?.into_iter().flatten().collect();
        paired.open(&whole, self.max_age)
    }
}

/// The DM DiscFast's remote control talks in, once paired: its messages go
/// to [`inbox`] alone, and it's left out of the DM list.
static CHANNEL: std::sync::RwLock<Option<String>> = std::sync::RwLock::new(None);
static INBOX: std::sync::OnceLock<tokio::sync::broadcast::Sender<String>> =
    std::sync::OnceLock::new();

pub fn set_channel(channel: Option<String>) {
    *CHANNEL
        .write()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = channel;
}

pub fn is_remote_channel(channel: &str) -> bool {
    CHANNEL
        .read()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .as_deref()
        == Some(channel)
}

fn sender() -> &'static tokio::sync::broadcast::Sender<String> {
    INBOX.get_or_init(|| tokio::sync::broadcast::channel(256).0)
}

/// What came in the remote control's DM, as it comes.
pub fn inbox() -> tokio::sync::broadcast::Receiver<String> {
    sender().subscribe()
}

/// A message of the remote control's DM, handed on.
pub fn deliver(text: &str) {
    if is_ours(text) {
        let _ = sender().send(text.to_owned());
    }
}

/// Whether a message's text belongs to the remote control.
pub fn is_ours(text: &str) -> bool {
    text.starts_with(TAG)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paired_both() -> (Paired, Paired) {
        let digits = "123456";
        let (offer, sent) = Offer::new(digits);
        let (answered, agent_key) = answer(&sent, digits).expect("right digits");
        let key = offer.accept(&answered).expect("a true answer");
        assert_eq!(key, agent_key, "both hold one key");
        (
            Paired::new("bot".into(), "dm".into(), key),
            Paired::new("me".into(), "dm".into(), agent_key),
        )
    }

    #[test]
    fn pairing_needs_the_digits() {
        let (_, sent) = Offer::new("123456");
        assert!(answer(&sent, "654321").is_none());
        let (offer, sent) = Offer::new("123456");
        let (answered, _) = answer(&sent, "123456").unwrap();
        // An answer from someone who didn't know the digits.
        let (other, _) = Offer::new("000000");
        let _ = other;
        let forged = answered.replace("A:", "A:x");
        assert!(offer.accept(&forged).is_none());
    }

    #[test]
    fn a_sealed_request_opens_only_with_the_key() {
        let (mine, theirs) = paired_both();
        let request = Request::Prompt {
            session: "s1".into(),
            text: "hola".into(),
        };
        let messages = mine.seal(&request);
        assert_eq!(messages.len(), 1);
        assert!(!messages[0].contains("hola"), "unreadable on Discord");
        let mut gathering = Gathering::default();
        assert_eq!(
            gathering.take::<Request>(&theirs, &messages[0]),
            Some(request)
        );
        let stranger = Paired::new("x".into(), "dm".into(), [7; 32]);
        assert_eq!(
            Gathering::default().take::<Request>(&stranger, &messages[0]),
            None
        );
    }

    #[test]
    fn a_long_reply_goes_in_parts_and_comes_back_whole() {
        let (mine, theirs) = paired_both();
        let reply = Reply::Entries {
            session: "s1".into(),
            entries: vec![Entry::Text {
                // Random, so squeezing leaves it long.
                text: (0..6_000)
                    .map(|_| char::from(b'a' + rand::random::<u8>() % 26))
                    .collect(),
            }],
        };
        let messages = theirs.seal(&reply);
        assert!(messages.len() > 1);
        assert!(
            messages
                .iter()
                .all(|message| message.chars().count() <= 2_000)
        );
        let mut gathering = Gathering::default();
        let mut whole = None;
        for message in messages.iter().rev() {
            whole = gathering.take::<Reply>(&mine, message).or(whole);
        }
        assert_eq!(whole, Some(reply));
    }

    #[test]
    fn a_conversation_is_squeezed_and_comes_back_the_same() {
        let (mine, theirs) = paired_both();
        let reply = Reply::History {
            session: "s1".into(),
            entries: (0..200)
                .map(|at| Entry::Text {
                    text: format!("Paso {at}: he revisado el archivo y las pruebas pasan."),
                })
                .collect(),
            older: false,
            more: true,
        };
        let messages = theirs.seal(&reply);
        let json = serde_json::to_vec(&reply).unwrap().len();
        let sent: usize = messages.iter().map(String::len).sum();
        assert!(sent * 3 < json, "{sent} sent for {json} of JSON");
        let mut gathering = Gathering::default();
        let mut whole = None;
        for message in &messages {
            whole = gathering.take::<Reply>(&mine, message).or(whole);
        }
        assert_eq!(whole, Some(reply));
        assert_eq!(unsqueeze(b"{}").as_deref(), Some(&b"{}"[..]));
    }

    #[test]
    fn a_sealed_message_sent_again_is_refused() {
        let (mine, theirs) = paired_both();
        let messages = mine.seal(&Request::State);
        assert_eq!(
            Gathering::default().take::<Request>(&theirs, &messages[0]),
            Some(Request::State)
        );
        assert_eq!(
            Gathering::default().take::<Request>(&theirs, &messages[0]),
            None,
            "the same message again"
        );
    }

    #[test]
    fn codes_read_back() {
        assert_eq!(
            read_code(" 1234567890-042133 "),
            Some(("1234567890".into(), "042133".into()))
        );
        assert_eq!(read_code("1234-12"), None);
        assert_eq!(read_code("abc-123456"), None);
        assert_eq!(new_digits().len(), 6);
    }
}
