//! `discfast --agent`: the home computer's half of the remote control. It
//! connects to Discord as the person's own bot, pairs with their DiscFast by
//! the code it shows, and runs Claude Code sessions for it in the folders
//! the person allowed, one `claude -p` run per instruction, resumed from
//! the last, its output streamed back sealed.
//!
//! It keeps everything under `<data>/agent/`: `agent.json` (the computer's
//! name and the folders), `sessions.json`, each session's conversation in
//! `history/`, and `status.json`, which DiscFast's settings read. A `stop`
//! file there ends it. The bot's token and the pairing stay in the
//! credential store, beside the Discord logins.

use std::{
    collections::{HashMap, VecDeque},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};

use anyhow::{Context as _, Result, anyhow};
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::{
    io::{AsyncBufReadExt, BufReader},
    process::Child,
    sync::mpsc,
};
use tokio_tungstenite::tungstenite::Message as Frame;

use super::{
    AGENT_PAIRING, AGENT_TOKEN, Entry, Gathering, Paired, Recent, Reply, Request, Session, Status,
    answer, new_digits, now_ms, pairing_code,
};

const API: &str = "https://discord.com/api/v10";
const GATEWAY: &str = "wss://gateway.discord.gg/?v=10&encoding=json";
/// The DMs the bot is sent, whose words a bot reads without a privileged
/// intent.
const DIRECT_MESSAGES: u64 = 1 << 12;
/// Between two messages to the DM, under Discord's five in five seconds.
const PACE: Duration = Duration::from_millis(1_100);
/// The most lines kept of one session's conversation.
const KEPT: usize = 400;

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
    /// The code to type in DiscFast, while it isn't paired.
    #[serde(default)]
    pub pairing: Option<String>,
    #[serde(default)]
    pub paired: bool,
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default)]
    pub pid: u32,
    /// The bot's id, for the link that invites it.
    #[serde(default)]
    pub bot: Option<String>,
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

/// Runs the agent until its `stop` file appears or its token is refused.
pub fn run(data: PathBuf) -> Result<()> {
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    // One agent for a data folder.
    std::fs::create_dir_all(folder(&data))?;
    let lock = std::fs::File::create(folder(&data).join("agent.lock"))?;
    if lock.try_lock().is_err() {
        return Err(anyhow!("The agent is already running."));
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
    histories: HashMap<String, Vec<Entry>>,
    running: HashMap<String, Child>,
    /// The tools each session may use beyond its mode, once allowed.
    allowed: HashMap<String, Vec<String>>,
    paired: Option<Paired>,
    digits: String,
    bot: String,
    outbox: mpsc::UnboundedSender<Outgoing>,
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
        histories: HashMap::new(),
        running: HashMap::new(),
        allowed: HashMap::new(),
        paired,
        digits,
        bot: bot.clone(),
        outbox,
        data: data.clone(),
    }));
    // Sessions left working when it last ended aren't any more.
    {
        let mut agent = lock(&agent);
        for session in &mut agent.sessions {
            if session.status == Status::Working {
                session.status = Status::Stopped;
            }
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
                for (_, mut child) in agent.running.drain() {
                    let _ = child.start_kill();
                }
                return Ok(());
            }
        }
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
    write_state(
        &agent.data,
        &State {
            state: state.into(),
            pairing: (!paired).then(|| pairing_code(&agent.bot, &agent.digits)),
            paired,
            error,
            pid: std::process::id(),
            bot: Some(agent.bot.clone()),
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
                        Some("READY") => tell_state(agent, "online", None),
                        Some("MESSAGE_CREATE") => {
                            on_message(agent, http, &event["d"], &mut gathering).await;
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

async fn on_message(
    agent: &Shared,
    http: &reqwest::Client,
    message: &Value,
    gathering: &mut Gathering,
) {
    let _ = http;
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
                    let _ = shared.outbox.send(Outgoing::Raw {
                        channel: channel.to_owned(),
                        text: reply,
                    });
                    drop(shared);
                    tell_state(agent, "online", None);
                    send_state(agent);
                }
                None => {
                    lock(agent).digits = new_digits();
                    tell_state(
                        agent,
                        "online",
                        Some("A wrong pairing code was tried.".into()),
                    );
                }
            }
        }
        Some(paired) if paired.peer == author && paired.channel == channel => {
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

fn send_state(agent: &Shared) {
    let agent = lock(agent);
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

fn handle(agent: &Shared, request: Request) {
    match request {
        Request::State => send_state(agent),
        Request::New { folder, name, mode } => {
            let mut shared = lock(agent);
            if !allowed(&shared.config, &folder) {
                send(
                    &shared,
                    Reply::Problem {
                        text: "That folder isn't allowed.".into(),
                    },
                );
                return;
            }
            let session = Session {
                id: format!("{:08x}", rand::random::<u32>()),
                name: if name.trim().is_empty() {
                    Path::new(&folder).file_name().map_or_else(
                        || folder.clone(),
                        |name| name.to_string_lossy().into_owned(),
                    )
                } else {
                    name
                },
                folder,
                mode,
                status: Status::Idle,
                updated: now_ms(),
                denied: Vec::new(),
                claude: None,
            };
            shared.sessions.push(session.clone());
            save_sessions(&shared);
            send(&shared, Reply::Session { session });
        }
        Request::Prompt { session, text } => start(agent, &session, text, false),
        Request::Allow { session } => {
            start(agent, &session, "Continúa: ya tienes permiso.".into(), true);
        }
        Request::Stop { session } => {
            let mut shared = lock(agent);
            if let Some(mut child) = shared.running.remove(&session) {
                let _ = child.start_kill();
            }
            if let Some(found) = shared.sessions.iter_mut().find(|found| found.id == session) {
                found.status = Status::Stopped;
                found.updated = now_ms();
                let session = found.clone();
                save_sessions(&shared);
                send(&shared, Reply::Session { session });
            }
        }
        Request::History { session } => {
            let mut shared = lock(agent);
            let entries = history(&mut shared, &session).clone();
            send(&shared, Reply::History { session, entries });
        }
        Request::Browse { path } => {
            let shared = lock(agent);
            if !allowed(&shared.config, &path) {
                send(
                    &shared,
                    Reply::Problem {
                        text: "That folder isn't allowed.".into(),
                    },
                );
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
                send(
                    &shared,
                    Reply::Problem {
                        text: "That folder isn't allowed.".into(),
                    },
                );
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
            let session = Session {
                id: format!("{:08x}", rand::random::<u32>()),
                name: if name.trim().is_empty() {
                    Path::new(&folder).file_name().map_or_else(
                        || folder.clone(),
                        |name| name.to_string_lossy().into_owned(),
                    )
                } else {
                    name
                },
                folder,
                mode: super::Mode::Edit,
                status: Status::Idle,
                updated: now_ms(),
                denied: Vec::new(),
                claude: Some(claude),
            };
            shared.sessions.push(session.clone());
            save_sessions(&shared);
            send(&shared, Reply::Session { session });
        }
        Request::Forget { session } => {
            let mut shared = lock(agent);
            if let Some(mut child) = shared.running.remove(&session) {
                let _ = child.start_kill();
            }
            shared.sessions.retain(|found| found.id != session);
            shared.histories.remove(&session);
            let _ = std::fs::remove_file(history_file(&shared.data, &session));
            save_sessions(&shared);
            send(&shared, Reply::Gone { session });
        }
    }
}

/// The computer's own Claude Code sessions, newest first, in allowed
/// folders: Claude Code keeps each as `~/.claude/projects/*/<id>.jsonl`,
/// whose first instruction names its folder. Only the newest few files are
/// read, and each only as far as its first instruction.
fn recent_sessions(config: &Config) -> Vec<Recent> {
    const LOOKED_AT: usize = 40;
    const LISTED: usize = 15;
    let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) else {
        return Vec::new();
    };
    let projects = PathBuf::from(home).join(".claude").join("projects");
    let mut files: Vec<(std::time::SystemTime, PathBuf)> = std::fs::read_dir(&projects)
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

fn history<'a>(agent: &'a mut Agent, session: &str) -> &'a mut Vec<Entry> {
    let data = agent.data.clone();
    agent
        .histories
        .entry(session.to_owned())
        .or_insert_with(|| {
            std::fs::read(history_file(&data, session))
                .ok()
                .and_then(|bytes| serde_json::from_slice(&bytes).ok())
                .unwrap_or_default()
        })
}

fn history_file(data: &Path, session: &str) -> PathBuf {
    folder(data).join("history").join(format!("{session}.json"))
}

/// Lines added to a session: kept, written down and sent.
fn add(agent: &mut Agent, session: &str, entries: Vec<Entry>) {
    if entries.is_empty() {
        return;
    }
    let data = agent.data.clone();
    let lines = history(agent, session);
    lines.extend(entries.iter().cloned());
    if lines.len() > KEPT {
        let over = lines.len() - KEPT;
        lines.drain(..over);
    }
    let _ = std::fs::create_dir_all(folder(&data).join("history"));
    let _ = std::fs::write(
        history_file(&data, session),
        serde_json::to_vec(&lines).unwrap_or_default(),
    );
    send(
        agent,
        Reply::Entries {
            session: session.to_owned(),
            entries,
        },
    );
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

fn set_status(
    agent: &mut Agent,
    session: &str,
    status: Status,
    denied: Vec<String>,
    claude: Option<String>,
) {
    if let Some(found) = agent.sessions.iter_mut().find(|found| found.id == session) {
        found.status = status;
        found.updated = now_ms();
        found.denied = denied;
        if claude.is_some() {
            found.claude = claude;
        }
        let session = found.clone();
        save_sessions(agent);
        send(agent, Reply::Session { session });
    }
}

/// One Claude Code run in a session: `text` as its instruction, resumed
/// from its last; with `allow`, what it was refused allowed from now on.
fn start(agent: &Shared, session: &str, text: String, allow: bool) {
    let mut shared = lock(agent);
    let Some(found) = shared
        .sessions
        .iter()
        .find(|found| found.id == session)
        .cloned()
    else {
        send(
            &shared,
            Reply::Problem {
                text: "That session is gone.".into(),
            },
        );
        return;
    };
    if shared.running.contains_key(session) {
        send(
            &shared,
            Reply::Problem {
                text: "It's still working.".into(),
            },
        );
        return;
    }
    if !allowed(&shared.config, &found.folder) {
        send(
            &shared,
            Reply::Problem {
                text: "That folder isn't allowed any more.".into(),
            },
        );
        return;
    }
    if allow {
        let denied = found.denied.clone();
        shared
            .allowed
            .entry(session.to_owned())
            .or_default()
            .extend(denied);
    }
    let tools = shared.allowed.get(session).cloned().unwrap_or_default();
    let mut command = match claude_command() {
        Ok(command) => command,
        Err(error) => {
            add(
                &mut shared,
                session,
                vec![Entry::Error {
                    text: format!("{error:#}"),
                }],
            );
            set_status(&mut shared, session, Status::Failed, Vec::new(), None);
            return;
        }
    };
    command
        .arg("-p")
        .arg(&text)
        .args(["--output-format", "stream-json", "--verbose"])
        .args(["--permission-mode", found.mode.flag()]);
    if let Some(claude) = &found.claude {
        command.args(["--resume", claude]);
    }
    if !tools.is_empty() {
        command.arg("--allowedTools").arg(tools.join(","));
    }
    command
        .current_dir(&found.folder)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true);
    #[cfg(windows)]
    command.creation_flags(0x0800_0000);
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(error) => {
            add(
                &mut shared,
                session,
                vec![Entry::Error {
                    text: format!("Claude Code didn't start: {error}"),
                }],
            );
            set_status(&mut shared, session, Status::Failed, Vec::new(), None);
            return;
        }
    };
    let stdout = child.stdout.take();
    shared.running.insert(session.to_owned(), child);
    if !allow {
        add(&mut shared, session, vec![Entry::You { text }]);
    }
    set_status(&mut shared, session, Status::Working, Vec::new(), None);
    drop(shared);
    let agent = agent.clone();
    let session = session.to_owned();
    tokio::spawn(async move {
        let started = std::time::Instant::now();
        let mut outcome = (Status::Idle, Vec::new(), None::<String>);
        if let Some(stdout) = stdout {
            let mut lines = BufReader::new(stdout).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let Ok(event) = serde_json::from_str::<Value>(&line) else {
                    continue;
                };
                let (entries, claude, ended) = read_event(&event);
                let mut shared = lock(&agent);
                if let Some(claude) = claude.clone() {
                    if let Some(found) =
                        shared.sessions.iter_mut().find(|found| found.id == session)
                    {
                        found.claude = Some(claude.clone());
                    }
                    outcome.2 = Some(claude);
                }
                add(&mut shared, &session, entries);
                if let Some(ended) = ended {
                    outcome.0 = ended.0;
                    outcome.1 = ended.1;
                }
            }
        }
        let mut shared = lock(&agent);
        let stopped = shared.running.remove(&session).is_none();
        let seconds = started.elapsed().as_secs();
        if stopped {
            return;
        }
        add(&mut shared, &session, vec![Entry::Done { seconds }]);
        let (status, denied, claude) = outcome;
        set_status(&mut shared, &session, status, denied, claude);
    });
}

/// What one line of `stream-json` adds: lines of the conversation, Claude
/// Code's session id, and how the run ended, once it has.
fn read_event(event: &Value) -> (Vec<Entry>, Option<String>, Option<(Status, Vec<String>)>) {
    let claude = event["session_id"].as_str().map(str::to_owned);
    match event["type"].as_str() {
        Some("assistant") => {
            let entries = event["message"]["content"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|part| match part["type"].as_str() {
                    Some("text") => part["text"]
                        .as_str()
                        .filter(|text| !text.trim().is_empty())
                        .map(|text| Entry::Text {
                            text: text.to_owned(),
                        }),
                    Some("tool_use") => Some(Entry::Tool {
                        name: part["name"].as_str().unwrap_or("tool").to_owned(),
                        detail: tool_detail(&part["input"]),
                    }),
                    _ => None,
                })
                .collect();
            (entries, claude, None)
        }
        Some("result") => {
            let mut denied: Vec<String> = event["permission_denials"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|denial| denial["tool_name"].as_str().map(str::to_owned))
                .collect();
            denied.sort();
            denied.dedup();
            let mut entries = Vec::new();
            let status = if !denied.is_empty() {
                entries.push(Entry::Denied {
                    tools: denied.clone(),
                });
                Status::Blocked
            } else if event["is_error"].as_bool() == Some(true) {
                if let Some(text) = event["result"].as_str() {
                    entries.push(Entry::Error {
                        text: text.to_owned(),
                    });
                }
                Status::Failed
            } else {
                Status::Idle
            };
            (entries, claude, Some((status, denied)))
        }
        _ => (Vec::new(), claude, None),
    }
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
                // The lines for one session waiting behind it go with it.
                let reply = match reply {
                    Reply::Entries {
                        session,
                        mut entries,
                    } => {
                        while let Some(Outgoing::Reply(Reply::Entries { session: next, .. })) =
                            queue.front()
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
                    other => other,
                };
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

    /// Claude Code for real, in a scratch folder and read only, to check
    /// what `stream-json` says: `cargo test -p yapfast-discord real_claude -- --ignored`.
    #[test]
    #[ignore = "runs Claude Code"]
    fn real_claude_streams_json() {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        runtime.block_on(async {
            let folder = tempfile::tempdir().unwrap();
            let mut command = claude_command().expect("Claude Code installed");
            command
                .arg("-p")
                .arg("Reply with just the word hola.")
                .args(["--output-format", "stream-json", "--verbose"])
                .args(["--permission-mode", Mode::Plan.flag()])
                .current_dir(folder.path())
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::piped());
            let output = command.output().await.expect("ran");
            let mut texts = Vec::new();
            let mut session = None;
            let mut ended = None;
            for line in String::from_utf8_lossy(&output.stdout).lines() {
                let Ok(event) = serde_json::from_str::<Value>(line) else {
                    continue;
                };
                let (entries, claude, end) = read_event(&event);
                texts.extend(entries);
                session = claude.or(session);
                ended = end.or(ended);
            }
            println!("{texts:?} {session:?} {ended:?}");
            assert!(session.is_some(), "a session id");
            assert_eq!(ended.map(|end| end.0), Some(Status::Idle));
            assert!(texts.iter().any(|entry| matches!(entry, Entry::Text { text } if text.to_lowercase().contains("hola"))));
        });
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
    fn stream_json_becomes_lines() {
        let text = json!({"type": "assistant", "session_id": "c1", "message": {"content": [
            {"type": "text", "text": "Hecho."},
            {"type": "tool_use", "name": "Bash", "input": {"command": "cargo test\nmore"}}
        ]}});
        let (entries, claude, ended) = read_event(&text);
        assert_eq!(claude.as_deref(), Some("c1"));
        assert!(ended.is_none());
        assert_eq!(
            entries,
            vec![
                Entry::Text {
                    text: "Hecho.".into()
                },
                Entry::Tool {
                    name: "Bash".into(),
                    detail: "cargo test".into()
                }
            ]
        );
        let result = json!({"type": "result", "session_id": "c1", "is_error": false,
            "permission_denials": [{"tool_name": "Bash"}, {"tool_name": "Bash"}]});
        let (entries, _, ended) = read_event(&result);
        assert_eq!(
            entries,
            vec![Entry::Denied {
                tools: vec!["Bash".into()]
            }]
        );
        assert_eq!(ended, Some((Status::Blocked, vec!["Bash".into()])));
    }
}
