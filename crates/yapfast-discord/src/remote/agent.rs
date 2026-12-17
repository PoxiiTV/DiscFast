//! `discfast --agent`: the home computer's half of the remote control. It
//! connects to Discord as the person's own bot, pairs with their DiscFast by
//! the code it shows, and runs Claude Code sessions for it in the folders
//! the person allowed, its output streamed back sealed.
//!
//! Each session in use is one Claude Code kept running
//! (`claude -p --input-format stream-json`): an instruction goes in at once,
//! even while it works; what it asks to be allowed comes out as a request
//! the panel answers (`--permission-prompt-tool stdio`); it can be
//! interrupted, and its mode and model changed, as it runs. One left idle a
//! while ends, to give its memory back, and starts again with `--resume`
//! when it's next needed.
//!
//! Nothing of a conversation is kept here: Claude Code writes each session
//! to `~/.claude/projects/*/<id>.jsonl`, the panel's history is read from
//! there, and so `claude --continue` or `claude --resume` at the computer
//! goes on from wherever the panel left it, and the other way round.
//!
//! It keeps under `<data>/agent/`: `agent.json` (the computer's name and the
//! folders), `sessions.json`, `last_message` (the DM's last message it
//! read, so those sent while it was off are read when it's back) and
//! `status.json`, which DiscFast's settings read. A `stop` file there ends
//! it. The bot's token and the pairing stay in the credential store, beside
//! the Discord logins.

use std::{
    collections::{HashMap, VecDeque},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant, SystemTime},
};

use anyhow::{Context as _, Result, anyhow};
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    process::Child,
    sync::mpsc,
};
use tokio_tungstenite::tungstenite::Message as Frame;

use super::{
    AGENT_PAIRING, AGENT_TOKEN, Ask, Entry, Gathering, Paired, Recent, Reply, Request, Session,
    Status, Todo, answer, new_digits, now_ms, pairing_code,
};

const API: &str = "https://discord.com/api/v10";
const GATEWAY: &str = "wss://gateway.discord.gg/?v=10&encoding=json";
/// The DMs the bot is sent, whose words a bot reads without a privileged
/// intent.
const DIRECT_MESSAGES: u64 = 1 << 12;
/// Between two messages to the DM, under Discord's five in five seconds.
const PACE: Duration = Duration::from_millis(1_100);
/// How many lines of a conversation one History sends.
const PAGE: usize = 60;
/// A Claude Code idle this long ends, to give its memory back.
const IDLE: Duration = Duration::from_secs(20 * 60);
/// A session's file changed this recently, with no Claude Code of the
/// agent's running it, is in use at the computer.
const AT_HOME: Duration = Duration::from_secs(90);
/// How much of a tool's output, or of what it was given, is sent.
const OUTPUT: usize = 2_000;
/// The same, in a History, which carries many.
const OUTPUT_IN_HISTORY: usize = 600;
/// How long pairing stays open once asked for at the computer.
const PAIRING_OPEN: Duration = Duration::from_secs(10 * 60);
/// Wrong codes that close pairing until it's asked for again.
const PAIRING_TRIES: u32 = 5;
/// Windows' CREATE_NO_WINDOW: Claude Code and git run without a console.
#[cfg(windows)]
const NO_WINDOW: u32 = 0x0800_0000;

/// What `agent.json` holds.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Config {
    #[serde(default)]
    pub computer: String,
    #[serde(default)]
    pub folders: Vec<String>,
}

/// What `status.json` says, for DiscFast's settings.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct State {
    /// `starting`, `online`, `offline` or `error`.
    pub state: String,
    /// The code to type in DiscFast, while pairing is open.
    #[serde(default)]
    pub pairing: Option<String>,
    /// When pairing closes, in Unix seconds, while it's open.
    #[serde(default)]
    pub pairing_until: Option<u64>,
    /// Pairing closed after too many wrong codes.
    #[serde(default)]
    pub pairing_refused: bool,
    #[serde(default)]
    pub paired: bool,
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default)]
    pub pid: u32,
    /// The bot's id, for the link that invites it.
    #[serde(default)]
    pub bot: Option<String>,
    /// When the program it runs was written, so DiscFast updated since
    /// starts a new agent in its place.
    #[serde(default)]
    pub program: u64,
}

/// When this program's file was written, in seconds: it changes as
/// DiscFast updates.
pub fn program_stamp() -> u64 {
    std::env::current_exe()
        .and_then(std::fs::metadata)
        .and_then(|meta| meta.modified())
        .ok()
        .and_then(|modified| modified.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |since| since.as_secs())
}

/// Whether this computer's agent runs an older DiscFast than this one.
pub fn outdated(state: &State) -> bool {
    // One from before DiscFast 0.8 says nothing of its program.
    matches!(state.state.as_str(), "online" | "starting") && state.program != program_stamp()
}

pub fn folder(data: &Path) -> PathBuf {
    data.join("agent")
}

pub fn read_config(data: &Path) -> Config {
    std::fs::read(folder(data).join("agent.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

pub fn write_config(data: &Path, config: &Config) -> Result<()> {
    std::fs::create_dir_all(folder(data))?;
    std::fs::write(
        folder(data).join("agent.json"),
        serde_json::to_vec_pretty(config)?,
    )?;
    Ok(())
}

pub fn read_state(data: &Path) -> Option<State> {
    let bytes = std::fs::read(folder(data).join("status.json")).ok()?;
    serde_json::from_slice(&bytes).ok()
}

fn write_state(data: &Path, state: &State) {
    let _ = std::fs::create_dir_all(folder(data));
    let _ = std::fs::write(
        folder(data).join("status.json"),
        serde_json::to_vec_pretty(state).unwrap_or_default(),
    );
}

/// Asks a running agent to end.
pub fn ask_stop(data: &Path) {
    let _ = std::fs::write(folder(data).join("stop"), b"stop");
}

/// Asks a running agent to take a pairing for the next ten minutes.
pub fn ask_pairing(data: &Path) {
    let _ = std::fs::write(folder(data).join("pair"), b"pair");
}

/// Asks a running agent to forget the device paired with it, at once.
pub fn ask_revoke(data: &Path) {
    let _ = std::fs::write(folder(data).join("revoke"), b"revoke");
}

/// The bot's user id, which a token's first part spells in base64.
pub fn bot_id(token: &str) -> Option<String> {
    use base64::{Engine, engine::general_purpose::STANDARD_NO_PAD};
    let first = token.trim().split('.').next()?;
    let bytes = STANDARD_NO_PAD.decode(first.trim_end_matches('=')).ok()?;
    let id = String::from_utf8(bytes).ok()?;
    id.bytes().all(|b| b.is_ascii_digit()).then_some(id)
}

/// The link that invites the bot to a server of the person's, which it
/// needs to share with them before it can talk to them in DMs.
pub fn invite_link(bot: &str) -> String {
    format!("https://discord.com/oauth2/authorize?client_id={bot}&scope=bot&permissions=0")
}

/// Runs the agent until its `stop` file appears or its token is refused;
/// with `replace`, in place of one already running, which is asked to end.
pub fn run(data: PathBuf, replace: bool) -> Result<()> {
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    // One agent for a data folder: one already running carries on, unless
    // this one replaces it.
    std::fs::create_dir_all(folder(&data))?;
    let lock = std::fs::File::create(folder(&data).join("agent.lock"))?;
    if lock.try_lock().is_err() {
        if !replace {
            return Ok(());
        }
        ask_stop(&data);
        let mut waited = 0;
        while lock.try_lock().is_err() {
            if waited >= 40 {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(500));
            waited += 1;
        }
    }
    let _ = std::fs::remove_file(folder(&data).join("stop"));
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()?;
    let result = runtime.block_on(main(data.clone()));
    if let Err(error) = &result {
        write_state(
            &data,
            &State {
                state: "error".into(),
                error: Some(format!("{error:#}")),
                pid: std::process::id(),
                ..State::default()
            },
        );
    } else {
        write_state(
            &data,
            &State {
                state: "offline".into(),
                ..State::default()
            },
        );
    }
    result
}

/// The agent's state the tasks share.
struct Agent {
    data: PathBuf,
    config: Config,
    sessions: Vec<Session>,
    /// The sessions whose Claude Code runs.
    live: HashMap<String, Live>,
    paired: Option<Paired>,
    digits: String,
    /// Until when a pairing is taken, while asked for at the computer.
    pairing_until: Option<Instant>,
    /// Wrong codes tried since pairing opened.
    pairing_fails: u32,
    bot: String,
    outbox: mpsc::UnboundedSender<Outgoing>,
    /// Each Claude Code started gets the next, so what one that ended says
    /// late isn't taken for its successor's.
    started: u64,
}

/// A session's running Claude Code.
struct Live {
    child: Child,
    /// What goes to its input: JSON lines.
    input: mpsc::UnboundedSender<String>,
    generation: u64,
    /// When it last did anything.
    last: Instant,
    /// When the turn at work began, for how long it took.
    turn: Option<Instant>,
    /// What it asked to be allowed, by its request's id: what it would use
    /// and the rules that would allow it from now on.
    asks: HashMap<String, (Value, Value)>,
    /// Its session file's size when it last finished, to see someone at the
    /// computer go on with it in between.
    size: Option<u64>,
    /// The last lines it wrote on its error output, for why it ended.
    errors: Arc<Mutex<VecDeque<String>>>,
}

/// What goes to Discord: a sealed reply, or a pairing answer as it is.
enum Outgoing {
    Reply(Reply),
    Raw { channel: String, text: String },
}

type Shared = Arc<Mutex<Agent>>;

fn lock(agent: &Shared) -> std::sync::MutexGuard<'_, Agent> {
    agent
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

async fn main(data: PathBuf) -> Result<()> {
    let token = crate::token::discfast_secret(AGENT_TOKEN)?
        .ok_or_else(|| anyhow!("No bot token: set it in Settings → DiscFast+ → Remote."))?;
    let bot = bot_id(&token).ok_or_else(|| anyhow!("That doesn't look like a bot token."))?;
    let paired: Option<Paired> = crate::token::discfast_secret(AGENT_PAIRING)?
        .and_then(|text| serde_json::from_str(&text).ok());
    let (outbox, outgoing) = mpsc::unbounded_channel();
    let digits = new_digits();
    let agent = Arc::new(Mutex::new(Agent {
        config: read_config(&data),
        sessions: read_sessions(&data),
        live: HashMap::new(),
        paired,
        digits,
        pairing_until: None,
        pairing_fails: 0,
        bot: bot.clone(),
        outbox,
        data: data.clone(),
        started: 0,
    }));
    for asked in ["pair", "revoke"] {
        let _ = std::fs::remove_file(folder(&data).join(asked));
    }
    // Nothing runs yet: what was at work when it last ended isn't.
    {
        let mut agent = lock(&agent);
        for session in &mut agent.sessions {
            if matches!(session.status, Status::Working | Status::Blocked) {
                session.status = Status::Stopped;
            }
            session.live = false;
            session.asks.clear();
            session.doing = None;
        }
        save_sessions(&agent);
    }
    tell_state(&agent, "starting", None);
    let http = reqwest::Client::builder()
        .user_agent("DiscordBot (https://github.com/PoxiiTV/DiscFast, 1)")
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(30))
        .build()?;
    tokio::spawn(sender(agent.clone(), http.clone(), token.clone(), outgoing));
    tokio::spawn(keeper(agent.clone()));
    tokio::spawn(asked(agent.clone()));
    let stop = folder(&data).join("stop");
    let mut backoff = 1;
    loop {
        tokio::select! {
            ended = gateway(&agent, &http, &token) => {
                match ended {
                    Err(error) if format!("{error:#}").contains("4004") => {
                        return Err(anyhow!("Discord refused the bot token."));
                    }
                    Err(error) => tracing::warn!(%error, "the agent's gateway closed"),
                    Ok(()) => {}
                }
                tell_state(&agent, "starting", None);
                tokio::time::sleep(Duration::from_secs(backoff)).await;
                backoff = (backoff * 2).min(60);
            }
            () = wait_for(&stop) => {
                let mut agent = lock(&agent);
                for (_, mut live) in agent.live.drain() {
                    let _ = live.child.start_kill();
                }
                return Ok(());
            }
        }
    }
}

/// Whether a pairing is taken now: none yet, asked for at the computer in
/// the last ten minutes, and not closed by wrong codes.
fn pairing_open(agent: &Agent) -> bool {
    agent.paired.is_none()
        && agent.pairing_fails < PAIRING_TRIES
        && agent
            .pairing_until
            .is_some_and(|until| Instant::now() < until)
}

/// What the computer's DiscFast asks of the agent, by the files it leaves:
/// `pair` opens pairing for ten minutes, with new digits; `revoke` forgets
/// the device paired, which can then do nothing. Pairing that ran out is
/// told closed.
async fn asked(agent: Shared) {
    let data = lock(&agent).data.clone();
    let (pair, revoke) = (folder(&data).join("pair"), folder(&data).join("revoke"));
    let mut was_open = false;
    loop {
        tokio::time::sleep(Duration::from_secs(1)).await;
        if revoke.exists() {
            let _ = std::fs::remove_file(&revoke);
            if crate::token::set_discfast_secret(AGENT_PAIRING, None).is_ok() {
                let mut shared = lock(&agent);
                shared.paired = None;
                for (_, mut live) in shared.live.drain() {
                    let _ = live.child.start_kill();
                }
                for session in &mut shared.sessions {
                    session.live = false;
                    session.asks.clear();
                    session.doing = None;
                }
                save_sessions(&shared);
            }
            tell_state(&agent, "online", None);
        }
        if pair.exists() {
            let _ = std::fs::remove_file(&pair);
            {
                let mut shared = lock(&agent);
                if shared.paired.is_none() {
                    shared.digits = new_digits();
                    shared.pairing_fails = 0;
                    shared.pairing_until = Some(Instant::now() + PAIRING_OPEN);
                }
            }
            tell_state(&agent, "online", None);
        }
        let open = pairing_open(&lock(&agent));
        if was_open && !open {
            tell_state(&agent, "online", None);
        }
        was_open = open;
    }
}

async fn wait_for(file: &Path) {
    while !file.exists() {
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
}

fn tell_state(agent: &Shared, state: &str, error: Option<String>) {
    let agent = lock(agent);
    let paired = agent.paired.is_some();
    let open = pairing_open(&agent);
    let until = agent
        .pairing_until
        .filter(|_| open)
        .map(|until| now_ms() / 1000 + until.saturating_duration_since(Instant::now()).as_secs());
    write_state(
        &agent.data,
        &State {
            state: state.into(),
            pairing: open.then(|| pairing_code(&agent.bot, &agent.digits)),
            pairing_until: until,
            pairing_refused: !paired && agent.pairing_fails >= PAIRING_TRIES,
            paired,
            error,
            pid: std::process::id(),
            bot: Some(agent.bot.clone()),
            program: program_stamp(),
        },
    );
}

/// One connection to Discord's gateway, until it closes.
async fn gateway(agent: &Shared, http: &reqwest::Client, token: &str) -> Result<()> {
    let (socket, _) = crate::websocket::connect(GATEWAY)
        .await
        .map_err(|error| anyhow!("{error}"))?;
    let (mut write, mut read) = socket.split();
    let hello: Value = match read.next().await {
        Some(Ok(Frame::Text(text))) => serde_json::from_str(&text)?,
        _ => return Err(anyhow!("no hello from the gateway")),
    };
    let every = hello["d"]["heartbeat_interval"].as_u64().unwrap_or(41_250);
    let identify = json!({
        "op": 2,
        "d": {
            "token": token,
            "intents": DIRECT_MESSAGES,
            "properties": {"os": std::env::consts::OS, "browser": "discfast-agent", "device": "discfast-agent"},
        }
    });
    write.send(Frame::Text(identify.to_string().into())).await?;
    let mut beat = tokio::time::interval(Duration::from_millis(every));
    beat.tick().await;
    let mut sequence = Value::Null;
    let mut gathering = Gathering::default();
    loop {
        tokio::select! {
            _ = beat.tick() => {
                let heartbeat = json!({"op": 1, "d": sequence});
                write.send(Frame::Text(heartbeat.to_string().into())).await?;
            }
            frame = read.next() => {
                let text = match frame {
                    Some(Ok(Frame::Text(text))) => text,
                    Some(Ok(Frame::Close(close))) => {
                        let code = close.map(|close| u16::from(close.code)).unwrap_or(0);
                        return Err(anyhow!("closed with {code}"));
                    }
                    Some(Ok(_)) => continue,
                    Some(Err(error)) => return Err(error.into()),
                    None => return Ok(()),
                };
                let event: Value = serde_json::from_str(&text)?;
                if !event["s"].is_null() {
                    sequence = event["s"].clone();
                }
                match event["op"].as_u64() {
                    Some(0) => match event["t"].as_str() {
                        Some("READY") => {
                            tell_state(agent, "online", None);
                            catch_up(agent, http, token).await;
                        }
                        Some("MESSAGE_CREATE") => {
                            on_message(agent, &event["d"], &mut gathering);
                        }
                        _ => {}
                    },
                    Some(7 | 9) => return Ok(()),
                    _ => {}
                }
            }
        }
    }
}

fn last_message_file(data: &Path) -> PathBuf {
    folder(data).join("last_message")
}

/// Notes the DM's message read last, by its Discord id, which grows.
fn read_up_to(agent: &Shared, id: &str) {
    let data = lock(agent).data.clone();
    let file = last_message_file(&data);
    let before = std::fs::read_to_string(&file)
        .ok()
        .and_then(|id| id.trim().parse::<u64>().ok());
    if let Ok(id) = id.parse::<u64>()
        && before.is_none_or(|before| id > before)
    {
        let _ = std::fs::write(file, id.to_string());
    }
}

/// What was sent to the DM while the agent was off, read in order: from
/// the last message it read, up to a day old.
async fn catch_up(agent: &Shared, http: &reqwest::Client, token: &str) {
    let (data, paired) = {
        let agent = lock(agent);
        (agent.data.clone(), agent.paired.clone())
    };
    let Some(paired) = paired else { return };
    let Some(after) = std::fs::read_to_string(last_message_file(&data))
        .ok()
        .map(|id| id.trim().to_owned())
        .filter(|id| !id.is_empty())
    else {
        return;
    };
    let url = format!(
        "{API}/channels/{}/messages?after={after}&limit=50",
        paired.channel
    );
    let Ok(response) = http
        .get(url)
        .header("Authorization", format!("Bot {token}"))
        .send()
        .await
    else {
        return;
    };
    let Ok(body) = response.text().await else {
        return;
    };
    let Ok(Value::Array(mut messages)) = serde_json::from_str::<Value>(&body) else {
        return;
    };
    // Discord gives the newest first.
    messages.sort_by_key(|message| {
        message["id"]
            .as_str()
            .and_then(|id| id.parse::<u64>().ok())
            .unwrap_or(0)
    });
    let mut gathering = Gathering::late();
    for message in &messages {
        on_message(agent, message, &mut gathering);
    }
}

fn on_message(agent: &Shared, message: &Value, gathering: &mut Gathering) {
    if message["author"]["bot"].as_bool() == Some(true) || !message["guild_id"].is_null() {
        return;
    }
    let (Some(author), Some(channel), Some(text)) = (
        message["author"]["id"].as_str(),
        message["channel_id"].as_str(),
        message["content"].as_str(),
    ) else {
        return;
    };
    let paired = lock(agent).paired.clone();
    match paired {
        // A pairing offer, while there's no pairing, checked against the
        // digits shown; a wrong one changes them, so they can't be guessed.
        None if text.starts_with("DFR1:P:") => {
            if !pairing_open(&lock(agent)) {
                return;
            }
            let digits = lock(agent).digits.clone();
            match answer(text, &digits) {
                Some((reply, key)) => {
                    let paired = Paired::new(author.to_owned(), channel.to_owned(), key);
                    if crate::token::set_discfast_secret(
                        AGENT_PAIRING,
                        Some(&serde_json::to_string(&paired).unwrap_or_default()),
                    )
                    .is_err()
                    {
                        return;
                    }
                    let mut shared = lock(agent);
                    shared.paired = Some(paired);
                    shared.pairing_until = None;
                    let _ = shared.outbox.send(Outgoing::Raw {
                        channel: channel.to_owned(),
                        text: reply,
                    });
                    drop(shared);
                    if let Some(id) = message["id"].as_str() {
                        read_up_to(agent, id);
                    }
                    tell_state(agent, "online", None);
                    send_state(agent);
                }
                None => {
                    {
                        let mut shared = lock(agent);
                        shared.digits = new_digits();
                        shared.pairing_fails += 1;
                    }
                    tell_state(
                        agent,
                        "online",
                        Some("A wrong pairing code was tried.".into()),
                    );
                }
            }
        }
        Some(paired) if paired.peer == author && paired.channel == channel => {
            if let Some(id) = message["id"].as_str() {
                read_up_to(agent, id);
            }
            if let Some(request) = gathering.take::<Request>(&paired, text) {
                handle(agent, request);
            }
        }
        _ => {}
    }
}

fn send(agent: &Agent, reply: Reply) {
    let _ = agent.outbox.send(Outgoing::Reply(reply));
}

fn problem(agent: &Agent, text: &str) {
    send(agent, Reply::Problem { text: text.into() });
}

fn send_state(agent: &Shared) {
    let mut agent = lock(agent);
    refresh_at_home(&mut agent);
    send(
        &agent,
        Reply::State {
            computer: computer_name(&agent.config),
            folders: agent.config.folders.clone(),
            sessions: agent.sessions.clone(),
        },
    );
}

fn computer_name(config: &Config) -> String {
    if !config.computer.trim().is_empty() {
        return config.computer.clone();
    }
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_else(|_| "PC".into())
}

fn session_name(name: String, folder: &str) -> String {
    if name.trim().is_empty() {
        Path::new(folder).file_name().map_or_else(
            || folder.to_owned(),
            |name| name.to_string_lossy().into_owned(),
        )
    } else {
        name.trim().to_owned()
    }
}

fn handle(agent: &Shared, request: Request) {
    match request {
        Request::State => send_state(agent),
        Request::New { folder, name, mode } => {
            let mut shared = lock(agent);
            if !allowed(&shared.config, &folder) {
                problem(&shared, "That folder isn't allowed.");
                return;
            }
            let session = Session {
                id: format!("{:08x}", rand::random::<u32>()),
                name: session_name(name, &folder),
                folder,
                mode,
                updated: now_ms(),
                ..Session::default()
            };
            shared.sessions.push(session.clone());
            save_sessions(&shared);
            send(&shared, Reply::Session { session });
        }
        Request::Prompt { session, text } => prompt(agent, &session, text),
        Request::Interrupt { session } => {
            let mut shared = lock(agent);
            if control(&mut shared, &session, json!({"subtype": "interrupt"})) {
                add(
                    &shared,
                    &session,
                    vec![Entry::Note {
                        text: "Interrupted.".into(),
                    }],
                );
                if let Some(live) = shared.live.get_mut(&session) {
                    live.asks.clear();
                }
                change(&mut shared, &session, |found| found.asks.clear());
            }
        }
        Request::Stop { session } => {
            let mut shared = lock(agent);
            if let Some(mut live) = shared.live.remove(&session) {
                let _ = live.child.start_kill();
            }
            change(&mut shared, &session, |found| {
                found.status = Status::Stopped;
                found.live = false;
                found.asks.clear();
                found.doing = None;
            });
        }
        Request::Answer {
            session,
            ask,
            allow,
            always,
        } => answer_ask(agent, &session, &ask, allow, always),
        Request::Mode { session, mode } => {
            let mut shared = lock(agent);
            control(
                &mut shared,
                &session,
                json!({"subtype": "set_permission_mode", "mode": mode.flag()}),
            );
            change(&mut shared, &session, |found| found.mode = mode);
        }
        Request::Model { session, model } => {
            let mut shared = lock(agent);
            if let Some(model) = &model {
                control(
                    &mut shared,
                    &session,
                    json!({"subtype": "set_model", "model": model}),
                );
            } else if let Some(mut live) = shared.live.remove(&session) {
                // Claude Code's own choice comes back with a new start.
                let _ = live.child.start_kill();
                change(&mut shared, &session, |found| found.live = false);
            }
            change(&mut shared, &session, |found| found.model = model);
        }
        Request::History { session, skip } => {
            let shared = lock(agent);
            let Some(found) = shared.sessions.iter().find(|found| found.id == session) else {
                return;
            };
            let entries = found
                .claude
                .as_deref()
                .and_then(transcript_file)
                .map(|file| transcript(&file).0)
                .unwrap_or_default();
            let (entries, more) = page(entries, skip as usize);
            send(
                &shared,
                Reply::History {
                    session,
                    entries,
                    older: skip > 0,
                    more,
                },
            );
        }
        Request::Browse { path } => {
            let shared = lock(agent);
            if !allowed(&shared.config, &path) {
                problem(&shared, "That folder isn't allowed.");
                return;
            }
            let folders = subfolders(Path::new(&path));
            send(&shared, Reply::Folder { path, folders });
        }
        Request::Recent => {
            let shared = lock(agent);
            let sessions = recent_sessions(&shared.config);
            send(&shared, Reply::Recent { sessions });
        }
        Request::Adopt {
            claude,
            folder,
            name,
        } => {
            let mut shared = lock(agent);
            if !allowed(&shared.config, &folder) {
                problem(&shared, "That folder isn't allowed.");
                return;
            }
            if let Some(found) = shared
                .sessions
                .iter()
                .find(|found| found.claude.as_deref() == Some(claude.as_str()))
            {
                let session = found.clone();
                send(&shared, Reply::Session { session });
                return;
            }
            let todos = transcript_file(&claude)
                .map(|file| transcript(&file).1)
                .unwrap_or_default();
            let session = Session {
                id: format!("{:08x}", rand::random::<u32>()),
                name: session_name(name, &folder),
                folder,
                updated: now_ms(),
                claude: Some(claude),
                todos,
                ..Session::default()
            };
            shared.sessions.push(session.clone());
            refresh_at_home(&mut shared);
            save_sessions(&shared);
            if let Some(session) = shared.sessions.last().cloned() {
                send(&shared, Reply::Session { session });
            }
        }
        Request::Forget { session } => {
            // Only the panel forgets it: Claude Code's own file stays.
            let mut shared = lock(agent);
            if let Some(mut live) = shared.live.remove(&session) {
                let _ = live.child.start_kill();
            }
            shared.sessions.retain(|found| found.id != session);
            save_sessions(&shared);
            send(&shared, Reply::Gone { session });
        }
        Request::Changes { session } => {
            let folder = lock(agent)
                .sessions
                .iter()
                .find(|found| found.id == session)
                .map(|found| found.folder.clone());
            let Some(folder) = folder else { return };
            let agent = agent.clone();
            tokio::spawn(async move {
                let text = changes(&folder).await;
                send(&lock(&agent), Reply::Changes { session, text });
            });
        }
    }
}

/// The latest `PAGE` lines past the `skip` latest, and whether there are
/// more before them.
fn page(mut entries: Vec<Entry>, skip: usize) -> (Vec<Entry>, bool) {
    let end = entries.len().saturating_sub(skip);
    let start = end.saturating_sub(PAGE);
    entries.truncate(end);
    (entries.split_off(start), start > 0)
}

/// Changes one session, then saves and tells it.
fn change(agent: &mut Agent, session: &str, apply: impl FnOnce(&mut Session)) {
    if let Some(found) = agent.sessions.iter_mut().find(|found| found.id == session) {
        apply(found);
        found.updated = now_ms();
        let session = found.clone();
        save_sessions(agent);
        send(agent, Reply::Session { session });
    }
}

/// Lines added to a session's conversation, sent on.
fn add(agent: &Agent, session: &str, entries: Vec<Entry>) {
    if !entries.is_empty() {
        send(
            agent,
            Reply::Entries {
                session: session.to_owned(),
                entries,
            },
        );
    }
}

/// Sends a control request to a session's running Claude Code; false when
/// none runs.
fn control(agent: &mut Agent, session: &str, request: Value) -> bool {
    let Some(live) = agent.live.get_mut(session) else {
        return false;
    };
    live.last = Instant::now();
    let line = json!({
        "type": "control_request",
        "request_id": format!("df-{:08x}", rand::random::<u32>()),
        "request": request,
    });
    live.input.send(line.to_string()).is_ok()
}

/// An instruction for a session: to its running Claude Code, which takes
/// it at once even mid-task, or one started for it.
fn prompt(agent: &Shared, session: &str, text: String) {
    let mut shared = lock(agent);
    let Some(found) = shared
        .sessions
        .iter()
        .find(|found| found.id == session)
        .cloned()
    else {
        problem(&shared, "That session is gone.");
        return;
    };
    if !allowed(&shared.config, &found.folder) {
        problem(&shared, "That folder isn't allowed any more.");
        return;
    }
    // Gone on with at the computer since: started again, to read it all.
    let file = found.claude.as_deref().and_then(transcript_file);
    if let Some(live) = shared.live.get(session)
        && live.turn.is_none()
        && live.asks.is_empty()
        && let (Some(size), Some(file)) = (live.size, &file)
        && file_size(file) != Some(size)
        && let Some(mut live) = shared.live.remove(session)
    {
        let _ = live.child.start_kill();
    }
    if !shared.live.contains_key(session)
        && let Err(error) = start(agent, &mut shared, &found)
    {
        add(
            &shared,
            session,
            vec![Entry::Error {
                text: format!("{error:#}"),
            }],
        );
        change(&mut shared, session, |found| found.status = Status::Failed);
        return;
    }
    let line = json!({
        "type": "user",
        "message": {"role": "user", "content": text},
    });
    if let Some(live) = shared.live.get_mut(session) {
        live.last = Instant::now();
        live.turn.get_or_insert_with(Instant::now);
        let _ = live.input.send(line.to_string());
    }
    add(&shared, session, vec![Entry::You { text }]);
    change(&mut shared, session, |found| {
        found.live = true;
        found.at_home = false;
        if found.status != Status::Blocked {
            found.status = Status::Working;
        }
    });
}

/// Answers what a session asked to be allowed.
fn answer_ask(agent: &Shared, session: &str, ask: &str, allow: bool, always: bool) {
    let mut shared = lock(agent);
    let Some(live) = shared.live.get_mut(session) else {
        change(&mut shared, session, |found| found.asks.clear());
        return;
    };
    let Some((input, rules)) = live.asks.remove(ask) else {
        return;
    };
    live.last = Instant::now();
    let mut response = if allow {
        json!({"behavior": "allow", "updatedInput": input})
    } else {
        json!({"behavior": "deny", "message": "The person refused this from DiscFast."})
    };
    if allow && always && rules.is_array() {
        response["updatedPermissions"] = rules;
    }
    let line = json!({
        "type": "control_response",
        "response": {"subtype": "success", "request_id": ask, "response": response},
    });
    let _ = live.input.send(line.to_string());
    let waiting = !live.asks.is_empty();
    change(&mut shared, session, |found| {
        found.asks.retain(|found| found.id != ask);
        if !waiting {
            found.status = Status::Working;
        }
    });
}

/// Starts a session's Claude Code, resumed from its file when it has one.
fn start(agent: &Shared, shared: &mut Agent, found: &Session) -> Result<()> {
    let mut command = claude_command()?;
    command
        .args(["-p", "--input-format", "stream-json"])
        .args(["--output-format", "stream-json", "--verbose"])
        .args(["--permission-prompt-tool", "stdio"])
        .args(["--permission-mode", found.mode.flag()]);
    if let Some(claude) = &found.claude {
        command.args(["--resume", claude]);
    }
    if let Some(model) = &found.model {
        command.args(["--model", model]);
    }
    command
        .current_dir(&found.folder)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true);
    #[cfg(windows)]
    command.creation_flags(NO_WINDOW);
    let mut child = command.spawn().context("Claude Code didn't start")?;
    let (Some(stdin), Some(stdout), Some(stderr)) =
        (child.stdin.take(), child.stdout.take(), child.stderr.take())
    else {
        return Err(anyhow!("Claude Code didn't start"));
    };
    shared.started += 1;
    let generation = shared.started;
    let (input, mut lines) = mpsc::unbounded_channel::<String>();
    tokio::spawn(async move {
        let mut stdin = stdin;
        while let Some(line) = lines.recv().await {
            if stdin.write_all(line.as_bytes()).await.is_err()
                || stdin.write_all(b"\n").await.is_err()
                || stdin.flush().await.is_err()
            {
                return;
            }
        }
    });
    let errors = Arc::new(Mutex::new(VecDeque::new()));
    tokio::spawn({
        let errors = errors.clone();
        async move {
            let mut lines = BufReader::new(stderr).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let mut errors = errors
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                errors.push_back(line);
                if errors.len() > 5 {
                    errors.pop_front();
                }
            }
        }
    });
    shared.live.insert(
        found.id.clone(),
        Live {
            child,
            input,
            generation,
            last: Instant::now(),
            turn: None,
            asks: HashMap::new(),
            size: None,
            errors,
        },
    );
    let agent = agent.clone();
    let session = found.id.clone();
    tokio::spawn(async move {
        let mut lines = BufReader::new(stdout).lines();
        while let Ok(Some(line)) = lines.next_line().await {
            if let Ok(event) = serde_json::from_str::<Value>(&line) {
                on_event(&agent, &session, generation, &event);
            }
        }
        ended(&agent, &session, generation);
    });
    Ok(())
}

/// A session's Claude Code ended, by itself or stopped.
fn ended(agent: &Shared, session: &str, generation: u64) {
    let mut shared = lock(agent);
    let Some(live) = shared
        .live
        .get(session)
        .filter(|live| live.generation == generation)
    else {
        return;
    };
    let working = live.turn.is_some();
    let why = live
        .errors
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .iter()
        .cloned()
        .collect::<Vec<_>>()
        .join("\n");
    shared.live.remove(session);
    if working {
        let text = if why.trim().is_empty() {
            "Claude Code stopped.".to_owned()
        } else {
            why
        };
        add(&shared, session, vec![Entry::Error { text }]);
    }
    change(&mut shared, session, |found| {
        found.live = false;
        found.asks.clear();
        found.doing = None;
        if working {
            found.status = Status::Failed;
        }
    });
}

/// One line of a session's Claude Code.
fn on_event(agent: &Shared, session: &str, generation: u64, event: &Value) {
    let mut shared = lock(agent);
    let Some(live) = shared
        .live
        .get_mut(session)
        .filter(|live| live.generation == generation)
    else {
        return;
    };
    live.last = Instant::now();
    match event["type"].as_str() {
        Some("system") => {
            if let Some(claude) = event["session_id"].as_str().map(str::to_owned) {
                change(&mut shared, session, |found| found.claude = Some(claude));
            }
        }
        Some("assistant") => {
            live.turn.get_or_insert_with(Instant::now);
            let parts = event["message"]["content"].as_array().cloned();
            let entries = assistant_entries(parts.as_deref().unwrap_or_default(), OUTPUT);
            let usage = &event["message"]["usage"];
            let context = [
                "input_tokens",
                "cache_creation_input_tokens",
                "cache_read_input_tokens",
            ]
            .iter()
            .filter_map(|key| usage[*key].as_u64())
            .sum::<u64>();
            let todos = parts
                .as_deref()
                .unwrap_or_default()
                .iter()
                .rev()
                .find(|part| part["name"] == "TodoWrite")
                .map(|part| todos(&part["input"]));
            let doing = entries.iter().rev().find_map(|entry| match entry {
                Entry::Tool { name, detail, .. } => Some(format!("{name} · {detail}")),
                _ => None,
            });
            add(&shared, session, entries);
            change(&mut shared, session, |found| {
                if found.status != Status::Blocked {
                    found.status = Status::Working;
                }
                if context > 0 {
                    found.context = context;
                }
                if let Some(todos) = todos {
                    found.todos = todos;
                }
                if doing.is_some() {
                    found.doing = doing;
                }
            });
        }
        Some("user") => {
            let parts = event["message"]["content"].as_array().cloned();
            let entries = outputs(parts.as_deref().unwrap_or_default(), OUTPUT);
            add(&shared, session, entries);
        }
        Some("result") => {
            let seconds = live.turn.take().map_or(0, |turn| turn.elapsed().as_secs());
            let file = event["session_id"]
                .as_str()
                .and_then(transcript_file)
                .and_then(|file| file_size(&file));
            live.size = file;
            let waiting = !live.asks.is_empty();
            let mut entries = Vec::new();
            let subtype = event["subtype"].as_str().unwrap_or_default();
            if event["is_error"].as_bool() == Some(true) && subtype != "error_during_execution" {
                let text = event["result"]
                    .as_str()
                    .map_or_else(|| subtype.replace('_', " "), str::to_owned);
                entries.push(Entry::Error { text });
            }
            entries.push(Entry::Done { seconds });
            add(&shared, session, entries);
            change(&mut shared, session, |found| {
                found.doing = None;
                if !waiting {
                    found.status = Status::Idle;
                }
            });
        }
        Some("control_request") if event["request"]["subtype"] == "can_use_tool" => {
            let Some(id) = event["request_id"].as_str().map(str::to_owned) else {
                return;
            };
            let request = &event["request"];
            let tool = request["tool_name"].as_str().unwrap_or("tool").to_owned();
            let input = request["input"].clone();
            live.asks.insert(
                id.clone(),
                (input.clone(), request["permission_suggestions"].clone()),
            );
            let ask = Ask {
                id,
                detail: tool_detail(&input),
                body: tool_body(&tool, &input, OUTPUT),
                tool,
            };
            change(&mut shared, session, |found| {
                found.asks.push(ask);
                found.status = Status::Blocked;
            });
        }
        Some("control_request") => {
            // Anything else it asks, such as a hook's callback, it's told
            // isn't here.
            if let Some(id) = event["request_id"].as_str() {
                let line = json!({
                    "type": "control_response",
                    "response": {"subtype": "error", "request_id": id, "error": "not supported"},
                });
                let _ = live.input.send(line.to_string());
            }
        }
        _ => {}
    }
}

/// What Claude said, and the tools it used, from a message's parts.
fn assistant_entries(parts: &[Value], cut: usize) -> Vec<Entry> {
    parts
        .iter()
        .filter_map(|part| match part["type"].as_str() {
            Some("text") => part["text"]
                .as_str()
                .filter(|text| !text.trim().is_empty())
                .map(|text| Entry::Text {
                    text: text.to_owned(),
                }),
            Some("tool_use") => {
                let name = part["name"].as_str().unwrap_or("tool").to_owned();
                Some(Entry::Tool {
                    id: part["id"].as_str().unwrap_or_default().to_owned(),
                    detail: tool_detail(&part["input"]),
                    body: tool_body(&name, &part["input"], cut),
                    name,
                })
            }
            _ => None,
        })
        .collect()
}

/// What tools gave back, from a user message's parts.
fn outputs(parts: &[Value], cut: usize) -> Vec<Entry> {
    parts
        .iter()
        .filter(|part| part["type"] == "tool_result")
        .map(|part| {
            let text = match &part["content"] {
                Value::String(text) => text.clone(),
                Value::Array(pieces) => pieces
                    .iter()
                    .filter_map(|piece| piece["text"].as_str())
                    .collect::<Vec<_>>()
                    .join("\n"),
                _ => String::new(),
            };
            Entry::Output {
                id: part["tool_use_id"].as_str().unwrap_or_default().to_owned(),
                text: clip(&text, cut),
                failed: part["is_error"].as_bool() == Some(true),
            }
        })
        .collect()
}

/// A task list as TodoWrite gave it.
fn todos(input: &Value) -> Vec<Todo> {
    input["todos"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|todo| {
            Some(Todo {
                text: todo["content"].as_str()?.to_owned(),
                state: todo["status"].as_str().unwrap_or("pending").to_owned(),
            })
        })
        .collect()
}

/// At most `cut` characters of `text`, marked when cut.
fn clip(text: &str, cut: usize) -> String {
    let text = text.trim_end();
    if text.chars().count() <= cut {
        return text.to_owned();
    }
    let mut short: String = text.chars().take(cut).collect();
    short.push_str("\n…");
    short
}

/// Where Claude Code keeps a session: `~/.claude/projects/<folder>/<id>.jsonl`.
fn transcript_file(claude: &str) -> Option<PathBuf> {
    if claude.is_empty()
        || !claude
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-')
    {
        return None;
    }
    let projects = claude_home()?.join("projects");
    std::fs::read_dir(projects)
        .ok()?
        .flatten()
        .map(|project| project.path().join(format!("{claude}.jsonl")))
        .find(|file| file.is_file())
}

fn claude_home() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(|home| PathBuf::from(home).join(".claude"))
}

fn file_size(file: &Path) -> Option<u64> {
    std::fs::metadata(file).ok().map(|meta| meta.len())
}

/// A session's conversation as Claude Code wrote it, and its last task
/// list: what the person asked, what Claude said, the tools it used and
/// what they gave back. Side tasks' lines and what Claude Code writes for
/// itself are left out.
fn transcript(file: &Path) -> (Vec<Entry>, Vec<Todo>) {
    use std::io::BufRead;
    let mut entries = Vec::new();
    let mut last_todos = Vec::new();
    let Ok(opened) = std::fs::File::open(file) else {
        return (entries, last_todos);
    };
    for line in std::io::BufReader::new(opened)
        .lines()
        .map_while(Result::ok)
    {
        let Ok(event) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        if event["isSidechain"] == true || event["isMeta"] == true {
            continue;
        }
        let content = &event["message"]["content"];
        match event["type"].as_str() {
            Some("user") => match content {
                Value::String(text) if !text.trim_start().starts_with('<') => {
                    entries.push(Entry::You { text: text.clone() });
                }
                Value::Array(parts) => {
                    entries.extend(outputs(parts, OUTPUT_IN_HISTORY));
                    for part in parts {
                        if let Some(text) = part["text"].as_str()
                            && part["type"] == "text"
                            && !text.trim_start().starts_with('<')
                        {
                            entries.push(Entry::You {
                                text: text.to_owned(),
                            });
                        }
                    }
                }
                _ => {}
            },
            Some("assistant") => {
                let parts = content.as_array().map(Vec::as_slice).unwrap_or_default();
                entries.extend(assistant_entries(parts, OUTPUT_IN_HISTORY));
                if let Some(todo) = parts.iter().rev().find(|part| part["name"] == "TodoWrite") {
                    last_todos = todos(&todo["input"]);
                }
            }
            _ => {}
        }
    }
    (entries, last_todos)
}

/// Whether someone at the computer is using each session, by its file
/// changing with none of the agent's Claude Codes at work on it.
fn refresh_at_home(agent: &mut Agent) -> Vec<Session> {
    let now = SystemTime::now();
    let mut changed = Vec::new();
    for session in &mut agent.sessions {
        let Some(file) = session.claude.as_deref().and_then(transcript_file) else {
            continue;
        };
        let at_home = match agent.live.get(&session.id) {
            Some(live) => {
                live.turn.is_none()
                    && live.asks.is_empty()
                    && live.size.is_some()
                    && file_size(&file) != live.size
            }
            None => std::fs::metadata(&file)
                .and_then(|meta| meta.modified())
                .ok()
                .and_then(|modified| now.duration_since(modified).ok())
                .is_some_and(|since| since < AT_HOME),
        };
        if session.at_home != at_home {
            session.at_home = at_home;
            changed.push(session.clone());
        }
    }
    changed
}

/// Every while: tells which sessions are in use at the computer, and ends
/// the Claude Codes left idle, to give their memory back.
async fn keeper(agent: Shared) {
    let mut every = tokio::time::interval(Duration::from_secs(20));
    loop {
        every.tick().await;
        let mut shared = lock(&agent);
        let idle: Vec<String> = shared
            .live
            .iter()
            .filter(|(_, live)| {
                live.turn.is_none() && live.asks.is_empty() && live.last.elapsed() > IDLE
            })
            .map(|(session, _)| session.clone())
            .collect();
        for session in idle {
            if let Some(mut live) = shared.live.remove(&session) {
                let _ = live.child.start_kill();
            }
            change(&mut shared, &session, |found| found.live = false);
        }
        for session in refresh_at_home(&mut shared) {
            send(&shared, Reply::Session { session });
        }
    }
}

/// What changed in a folder, as git sees it: the files and how much.
async fn changes(folder: &str) -> String {
    let run = |args: &'static [&'static str]| {
        let mut command = tokio::process::Command::new("git");
        command
            .arg("-C")
            .arg(folder)
            .args(args)
            .stdin(std::process::Stdio::null())
            .kill_on_drop(true);
        #[cfg(windows)]
        command.creation_flags(NO_WINDOW);
        async move {
            let output = tokio::time::timeout(Duration::from_secs(20), command.output())
                .await
                .ok()?
                .ok()?;
            output
                .status
                .success()
                .then(|| String::from_utf8_lossy(&output.stdout).into_owned())
        }
    };
    let Some(status) = run(&["status", "--short", "--branch"]).await else {
        return "This folder isn't a git repository.".into();
    };
    let stat = run(&["diff", "HEAD", "--stat"]).await.unwrap_or_default();
    clip(&format!("{status}\n{stat}"), 6_000)
}

/// The computer's own Claude Code sessions, newest first, in allowed
/// folders: Claude Code keeps each as `~/.claude/projects/*/<id>.jsonl`,
/// whose first instruction names its folder. Only the newest few files are
/// read, and each only as far as its first instruction.
fn recent_sessions(config: &Config) -> Vec<Recent> {
    const LOOKED_AT: usize = 40;
    const LISTED: usize = 15;
    let Some(projects) = claude_home().map(|home| home.join("projects")) else {
        return Vec::new();
    };
    let mut files: Vec<(SystemTime, PathBuf)> = std::fs::read_dir(&projects)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|project| std::fs::read_dir(project.path()).ok())
        .flatten()
        .flatten()
        .filter(|file| file.path().extension().is_some_and(|ext| ext == "jsonl"))
        .filter_map(|file| Some((file.metadata().ok()?.modified().ok()?, file.path())))
        .collect();
    files.sort_by(|a, b| b.0.cmp(&a.0));
    files
        .into_iter()
        .take(LOOKED_AT)
        .filter_map(|(modified, path)| {
            let (folder, first) = first_instruction(&path)?;
            allowed(config, &folder).then(|| Recent {
                claude: path
                    .file_stem()
                    .map(|stem| stem.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                folder,
                first,
                updated: modified
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |since| since.as_millis() as u64),
            })
        })
        .take(LISTED)
        .collect()
}

/// A session file's folder and first instruction, read no further than
/// needed, and at most two thousand lines in.
fn first_instruction(path: &Path) -> Option<(String, String)> {
    use std::io::BufRead;
    let file = std::io::BufReader::new(std::fs::File::open(path).ok()?);
    for line in file.lines().take(2_000) {
        let line = line.ok()?;
        if !line.contains("\"type\":\"user\"") {
            continue;
        }
        let Ok(event) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        let Some(text) = event["message"]["content"].as_str() else {
            continue;
        };
        // What Claude Code writes itself (commands, caveats) isn't asked.
        if text.trim_start().starts_with('<') {
            continue;
        }
        let folder = event["cwd"].as_str()?.to_owned();
        let first: String = text
            .lines()
            .next()
            .unwrap_or_default()
            .chars()
            .take(120)
            .collect();
        return Some((folder, first));
    }
    None
}

/// The folders inside `path`, by name, without hidden or system ones, sorted
/// and at most five hundred.
fn subfolders(path: &Path) -> Vec<String> {
    let mut folders: Vec<String> = std::fs::read_dir(path)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| !name.starts_with('.') && !name.starts_with('$'))
        .filter(|name| !matches!(name.as_str(), "System Volume Information" | "node_modules"))
        .collect();
    folders.sort_by_key(|name| name.to_lowercase());
    folders.truncate(500);
    folders
}

/// Whether `folder` is one the person allowed, or inside one.
fn allowed(config: &Config, folder: &str) -> bool {
    let folder = Path::new(folder);
    config
        .folders
        .iter()
        .any(|allowed| folder.starts_with(Path::new(allowed)))
        && !folder
            .components()
            .any(|part| part == std::path::Component::ParentDir)
}

fn read_sessions(data: &Path) -> Vec<Session> {
    std::fs::read(folder(data).join("sessions.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn save_sessions(agent: &Agent) {
    let _ = std::fs::create_dir_all(folder(&agent.data));
    let _ = std::fs::write(
        folder(&agent.data).join("sessions.json"),
        serde_json::to_vec_pretty(&agent.sessions).unwrap_or_default(),
    );
}

/// A tool's input in a line: its command, file, pattern or description.
fn tool_detail(input: &Value) -> String {
    let text = [
        "command",
        "file_path",
        "path",
        "pattern",
        "url",
        "description",
        "prompt",
    ]
    .iter()
    .find_map(|key| input[*key].as_str())
    .unwrap_or_default();
    let line = text.lines().next().unwrap_or_default();
    let mut short: String = line.chars().take(160).collect();
    if line.chars().count() > 160 {
        short.push('…');
    }
    short
}

/// The whole of what a tool was given, as the person would check it: the
/// command, an edit's lines before and after, a new file's start.
fn tool_body(tool: &str, input: &Value, cut: usize) -> String {
    let text = |key: &str| input[key].as_str().unwrap_or_default();
    let body = match tool {
        "Bash" | "PowerShell" => text("command").to_owned(),
        "Edit" => {
            let lines = |prefix: &str, text: &str| {
                text.lines()
                    .map(|line| format!("{prefix} {line}"))
                    .collect::<Vec<_>>()
                    .join("\n")
            };
            format!(
                "{}\n{}\n{}",
                text("file_path"),
                lines("-", text("old_string")),
                lines("+", text("new_string"))
            )
        }
        "Write" => format!("{}\n{}", text("file_path"), text("content")),
        "Read" | "Glob" | "Grep" | "WebFetch" | "WebSearch" => String::new(),
        _ => {
            if input.as_object().is_some_and(|fields| fields.is_empty()) {
                String::new()
            } else {
                serde_json::to_string_pretty(input).unwrap_or_default()
            }
        }
    };
    clip(&body, cut)
}

/// How to start Claude Code here: its own `claude` program, or, for an npm
/// install on Windows, Node with its script, so no shell reads the
/// instruction.
fn claude_command() -> Result<tokio::process::Command> {
    let paths: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|path| std::env::split_paths(&path).collect())
        .unwrap_or_default();
    let home = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from);
    let mut places = paths.clone();
    if let Some(home) = &home {
        places.push(home.join(".local").join("bin"));
        places.push(home.join(".claude").join("local"));
    }
    let program = if cfg!(windows) {
        "claude.exe"
    } else {
        "claude"
    };
    if let Some(found) = places
        .iter()
        .map(|dir| dir.join(program))
        .find(|path| path.is_file())
    {
        return Ok(tokio::process::Command::new(found));
    }
    #[cfg(windows)]
    for dir in &places {
        if dir.join("claude.cmd").is_file() {
            let package = dir
                .join("node_modules")
                .join("@anthropic-ai")
                .join("claude-code");
            // Newer packages carry the program itself, which the shim runs.
            let native = package.join("bin").join("claude.exe");
            if native.is_file() {
                return Ok(tokio::process::Command::new(native));
            }
            let script = package.join("cli.js");
            if script.is_file() {
                let mut command = tokio::process::Command::new("node");
                command.arg(script);
                return Ok(command);
            }
        }
    }
    Err(anyhow!(
        "Claude Code isn't installed on this computer, or isn't in its PATH."
    ))
    .context("looking for Claude Code")
}

/// Sends what the agent says, in order and paced, joining lines for one
/// session that wait together; and Discord's own answer to too many, waited
/// out.
async fn sender(
    agent: Shared,
    http: reqwest::Client,
    token: String,
    mut outgoing: mpsc::UnboundedReceiver<Outgoing>,
) {
    let mut queue: VecDeque<Outgoing> = VecDeque::new();
    loop {
        if queue.is_empty() {
            match outgoing.recv().await {
                Some(next) => queue.push_back(next),
                None => return,
            }
        }
        while let Ok(next) = outgoing.try_recv() {
            queue.push_back(next);
        }
        let Some(next) = queue.pop_front() else {
            continue;
        };
        let (channel, texts) = match next {
            Outgoing::Raw { channel, text } => (channel, vec![text]),
            Outgoing::Reply(reply) => {
                let reply = gather(reply, &mut queue);
                let Some(paired) = lock(&agent).paired.clone() else {
                    continue;
                };
                (paired.channel.clone(), paired.seal(&reply))
            }
        };
        for text in texts {
            post(&http, &token, &channel, &text).await;
            tokio::time::sleep(PACE).await;
        }
    }
}

/// A reply with what waits behind it that it stands for: the lines for one
/// session join, and a session's later state replaces its earlier.
fn gather(reply: Reply, queue: &mut VecDeque<Outgoing>) -> Reply {
    match reply {
        Reply::Entries {
            session,
            mut entries,
        } => {
            while let Some(Outgoing::Reply(Reply::Entries { session: next, .. })) = queue.front()
                && *next == session
            {
                if let Some(Outgoing::Reply(Reply::Entries { entries: more, .. })) =
                    queue.pop_front()
                {
                    entries.extend(more);
                }
            }
            Reply::Entries { session, entries }
        }
        Reply::Session { mut session } => {
            // Only the latest of a session's states matters.
            queue.retain(|waiting| match waiting {
                Outgoing::Reply(Reply::Session { session: later }) if later.id == session.id => {
                    session = later.clone();
                    false
                }
                _ => true,
            });
            Reply::Session { session }
        }
        other => other,
    }
}

async fn post(http: &reqwest::Client, token: &str, channel: &str, text: &str) {
    for _ in 0..5 {
        let response = http
            .post(format!("{API}/channels/{channel}/messages"))
            .header("Authorization", format!("Bot {token}"))
            .header("Content-Type", "application/json")
            .body(json!({"content": text}).to_string())
            .send()
            .await;
        match response {
            Ok(response) if response.status().as_u16() == 429 => {
                let wait = response
                    .text()
                    .await
                    .ok()
                    .and_then(|body| serde_json::from_str::<Value>(&body).ok())
                    .and_then(|body| body["retry_after"].as_f64())
                    .unwrap_or(2.0);
                tokio::time::sleep(Duration::from_secs_f64(wait.min(30.0))).await;
            }
            Ok(response) if !response.status().is_success() => {
                tracing::warn!(status = %response.status(), "the agent couldn't send");
                return;
            }
            Ok(_) => return,
            Err(error) => {
                tracing::warn!(%error, "the agent couldn't reach Discord");
                tokio::time::sleep(Duration::from_secs(2)).await;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::remote::Mode;

    /// Claude Code for real, in a scratch folder, kept running: an
    /// instruction, a second one sent while it works, and what it asks to be
    /// allowed: `cargo test -p yapfast-discord real_claude -- --ignored --nocapture`.
    #[test]
    #[ignore = "runs Claude Code"]
    fn real_claude_runs_live() {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        runtime.block_on(async {
            let folder = tempfile::tempdir().unwrap();
            let (outbox, mut out) = mpsc::unbounded_channel();
            let agent: Shared = Arc::new(Mutex::new(Agent {
                data: folder.path().to_owned(),
                config: Config {
                    computer: "test".into(),
                    folders: vec![folder.path().to_string_lossy().into_owned()],
                },
                sessions: vec![Session {
                    id: "s1".into(),
                    name: "test".into(),
                    folder: folder.path().to_string_lossy().into_owned(),
                    mode: Mode::Ask,
                    model: Some("haiku".into()),
                    ..Session::default()
                }],
                live: HashMap::new(),
                paired: None,
                digits: String::new(),
                pairing_until: None,
                pairing_fails: 0,
                bot: String::new(),
                outbox,
                started: 0,
            }));
            handle(
                &agent,
                Request::Prompt {
                    session: "s1".into(),
                    text: "Create the file hola.txt with the word hola, using the Write tool."
                        .into(),
                },
            );
            let mut asked = false;
            let mut second = false;
            let mut done = 0;
            let deadline = Instant::now() + Duration::from_secs(150);
            while Instant::now() < deadline && done < 2 {
                let Ok(Some(Outgoing::Reply(reply))) =
                    tokio::time::timeout(Duration::from_secs(60), out.recv()).await
                else {
                    break;
                };
                match &reply {
                    Reply::Session { session } => {
                        if let Some(ask) = session.asks.first()
                            && !asked
                        {
                            println!("asked: {} {} |{}|", ask.tool, ask.detail, ask.body);
                            asked = true;
                            handle(
                                &agent,
                                Request::Answer {
                                    session: "s1".into(),
                                    ask: ask.id.clone(),
                                    allow: true,
                                    always: false,
                                },
                            );
                        }
                        if session.status == Status::Working && !second {
                            second = true;
                            handle(
                                &agent,
                                Request::Prompt {
                                    session: "s1".into(),
                                    text: "Then say the word MANZANA.".into(),
                                },
                            );
                        }
                    }
                    Reply::Entries { entries, .. } => {
                        for entry in entries {
                            println!("{entry:?}");
                            if matches!(entry, Entry::Done { .. }) {
                                done += 1;
                            }
                        }
                    }
                    other => println!("{other:?}"),
                }
            }
            assert!(asked, "it asked to write the file");
            assert_eq!(
                std::fs::read_to_string(folder.path().join("hola.txt"))
                    .unwrap()
                    .trim(),
                "hola"
            );
            let claude = lock(&agent).sessions[0].claude.clone().expect("an id");
            let file = transcript_file(&claude).expect("Claude Code's file");
            let (entries, _) = transcript(&file);
            println!("{} lines in its file", entries.len());
            assert!(
                entries
                    .iter()
                    .any(|entry| matches!(entry, Entry::Tool { name, .. } if name == "Write"))
            );
            if let Some(mut live) = lock(&agent).live.remove("s1") {
                let _ = live.child.start_kill();
            }
        });
    }

    #[test]
    fn pairing_is_taken_only_when_asked_for_and_until_wrong_codes() {
        let (outbox, _out) = mpsc::unbounded_channel();
        let mut agent = Agent {
            data: PathBuf::new(),
            config: Config::default(),
            sessions: Vec::new(),
            live: HashMap::new(),
            paired: None,
            digits: "123456".into(),
            pairing_until: None,
            pairing_fails: 0,
            bot: String::new(),
            outbox,
            started: 0,
        };
        assert!(!pairing_open(&agent), "not until asked for");
        agent.pairing_until = Some(Instant::now() + PAIRING_OPEN);
        assert!(pairing_open(&agent));
        agent.pairing_fails = PAIRING_TRIES;
        assert!(!pairing_open(&agent), "closed by wrong codes");
        agent.pairing_fails = 0;
        agent.pairing_until = Some(Instant::now() - Duration::from_secs(1));
        assert!(!pairing_open(&agent), "closed once it ran out");
        agent.pairing_until = Some(Instant::now() + PAIRING_OPEN);
        agent.paired = Some(Paired::new("me".into(), "dm".into(), [1; 32]));
        assert!(!pairing_open(&agent), "never while paired");
    }

    #[test]
    fn a_folders_subfolders_are_listed_without_hidden_ones() {
        let root = std::env::temp_dir().join(format!("discfast-browse-{}", std::process::id()));
        for name in ["b", "A", ".git", "$RECYCLE.BIN", "node_modules"] {
            std::fs::create_dir_all(root.join(name)).unwrap();
        }
        std::fs::write(root.join("file.txt"), "").unwrap();
        assert_eq!(subfolders(&root), ["A", "b"]);
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// This computer's own sessions, read as the agent reads them:
    /// `cargo test -p yapfast-discord own_sessions -- --ignored --nocapture`.
    #[test]
    #[ignore = "reads this computer's Claude Code sessions"]
    fn own_sessions() {
        let config = Config {
            computer: String::new(),
            folders: vec!["F:\\".into(), "C:\\".into()],
        };
        let found = recent_sessions(&config);
        for recent in &found {
            println!("{} | {} | {}", recent.claude, recent.folder, recent.first);
        }
        assert!(!found.is_empty());
        let file = transcript_file(&found[0].claude).unwrap();
        let (entries, todos) = transcript(&file);
        println!("{} lines, {} todos", entries.len(), todos.len());
        let (shown, more) = page(entries, 0);
        println!("{} shown, more: {more}", shown.len());
    }

    #[test]
    fn a_tokens_first_part_is_the_bots_id() {
        // "1234567890123456789" in base64, as Discord writes it.
        assert_eq!(
            bot_id("MTIzNDU2Nzg5MDEyMzQ1Njc4OQ.Gx.yz").as_deref(),
            Some("1234567890123456789")
        );
        assert_eq!(bot_id("not a token"), None);
    }

    #[test]
    fn only_allowed_folders_and_what_is_inside_them() {
        let config = Config {
            computer: String::new(),
            folders: vec!["F:/Projects".into()],
        };
        assert!(allowed(&config, "F:/Projects"));
        assert!(allowed(&config, "F:/Projects/web"));
        assert!(!allowed(&config, "F:/Other"));
        assert!(!allowed(&config, "F:/Projects/../Other"));
    }

    #[test]
    fn a_session_file_becomes_its_conversation() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("c1.jsonl");
        let lines = [
            json!({"type": "user", "message": {"content": "<command-name>/clear</command-name>"}}),
            json!({"type": "user", "message": {"content": "Arregla el login"}}),
            json!({"type": "assistant", "message": {"content": [
                {"type": "text", "text": "Voy."},
                {"type": "tool_use", "id": "t1", "name": "Bash", "input": {"command": "cargo test"}},
                {"type": "tool_use", "id": "t2", "name": "TodoWrite", "input": {"todos": [
                    {"content": "Leer el login", "status": "completed"},
                    {"content": "Arreglarlo", "status": "in_progress"}]}}
            ]}}),
            json!({"type": "user", "message": {"content": [
                {"type": "tool_result", "tool_use_id": "t1", "content": "ok", "is_error": false}]}}),
            json!({"type": "assistant", "isSidechain": true, "message": {"content": [
                {"type": "text", "text": "a side task's"}]}}),
        ];
        std::fs::write(
            &file,
            lines
                .iter()
                .map(Value::to_string)
                .collect::<Vec<_>>()
                .join("\n"),
        )
        .unwrap();
        let (entries, todos) = transcript(&file);
        assert_eq!(entries.len(), 5, "{entries:?}");
        assert_eq!(
            entries[0],
            Entry::You {
                text: "Arregla el login".into()
            }
        );
        assert!(
            matches!(&entries[2], Entry::Tool { id, body, .. } if id == "t1" && body == "cargo test")
        );
        assert_eq!(
            entries[4],
            Entry::Output {
                id: "t1".into(),
                text: "ok".into(),
                failed: false
            }
        );
        assert_eq!(todos.len(), 2);
        assert_eq!(todos[1].state, "in_progress");
    }

    #[test]
    fn history_goes_in_pages_from_the_latest() {
        let entries: Vec<Entry> = (0..150)
            .map(|at| Entry::Text {
                text: at.to_string(),
            })
            .collect();
        let (latest, more) = page(entries.clone(), 0);
        assert_eq!(latest.len(), PAGE);
        assert_eq!(latest[0], Entry::Text { text: "90".into() });
        assert!(more);
        let (oldest, more) = page(entries, 120);
        assert_eq!(oldest.len(), 30);
        assert!(!more);
    }

    #[test]
    fn what_a_tool_was_given_reads_as_its_change() {
        let edit = json!({"file_path": "src/a.rs", "old_string": "let a = 1;", "new_string": "let a = 2;"});
        assert_eq!(
            tool_body("Edit", &edit, 100),
            "src/a.rs\n- let a = 1;\n+ let a = 2;"
        );
        assert_eq!(tool_body("Read", &json!({"file_path": "x"}), 100), "");
        assert_eq!(clip("abcdef", 3), "abc\n…");
    }

    #[test]
    fn a_sessions_later_state_replaces_its_earlier_in_the_queue() {
        let state = |status| {
            Outgoing::Reply(Reply::Session {
                session: Session {
                    id: "s1".into(),
                    status,
                    ..Session::default()
                },
            })
        };
        let mut queue: VecDeque<Outgoing> = [state(Status::Blocked), state(Status::Idle)].into();
        let Reply::Session { session } = gather(
            Reply::Session {
                session: Session {
                    id: "s1".into(),
                    status: Status::Working,
                    ..Session::default()
                },
            },
            &mut queue,
        ) else {
            panic!("a session");
        };
        assert_eq!(session.status, Status::Idle);
        assert!(queue.is_empty());
    }
}
