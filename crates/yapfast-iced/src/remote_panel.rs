//! DiscFast's remote control in the window: the panel that drives the
//! Claude Code sessions on the person's home computer, behind the PIN, and
//! Settings → DiscFast+'s Remote card, which runs this computer's agent
//! (`discfast --agent`) and pairs with another's. The panel's name is the
//! person's to choose; "Remote" until they do.

use std::time::Duration;

use iced::{
    Alignment, Element, Length, Padding, Task,
    widget::{Space, button, column, container, mouse_area, row, scrollable, text},
};
use yapfast_core::{
    application::Action,
    yapfast_discord::remote::{Ask, Entry, Mode, Request, Session, Status, agent},
};

use crate::{
    app::{App, Message},
    controls::{Kind, action, field},
    ctx::Ctx,
    fonts::BOLD,
    pictures::Icon,
    style::rounded,
};

/// The panel's fields, for focus.
const PIN: &str = "remote-pin";
const DRAFT: &str = "remote-draft";

/// The remote control's window state.
#[derive(Debug, Default)]
pub struct RemoteUi {
    pub open: bool,
    unlocked: bool,
    pin: String,
    wrong: bool,
    selected: Option<String>,
    draft: String,
    creating: bool,
    /// The list of the computer's own sessions, while open.
    taking: bool,
    new_name: String,
    /// The folder a new session starts in, as browsed on the computer.
    new_path: Option<String>,
    new_mode: Mode,
    /// The tools whose whole input and output show, by id.
    open_tools: std::collections::HashSet<String>,
    /// What changed in the session's folder shows.
    showing_changes: bool,
    /// Each session's status and asks when last looked at, for the
    /// notifications.
    seen: std::collections::HashMap<String, (Status, usize)>,
    /// A session asked for, opened once it comes: started in this folder,
    /// or taken up by this Claude Code id.
    awaited: Option<String>,
    /// What waits to be confirmed, as it gives more away.
    confirming: Option<Confirm>,
    // Settings' fields.
    code: String,
    token: String,
    folder: String,
    note: Option<(&'static str, bool)>,
    /// What this computer's agent last said of itself, and its folders.
    pub agent: Option<agent::State>,
    config: agent::Config,
}

/// What's confirmed before it's done.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Confirm {
    /// What it asked, allowed for the rest of the session.
    Always(String),
    /// Everything, without asking.
    Full,
}

#[derive(Clone, Debug)]
pub enum Event {
    Open,
    Close,
    Pin(String),
    Unlock,
    Refresh,
    Select(String),
    Draft(String),
    Send,
    /// Stops what it's doing, keeping the session.
    Interrupt,
    /// Ends its Claude Code.
    Stop,
    Answer {
        ask: String,
        allow: bool,
        always: bool,
    },
    SetMode(Mode),
    /// Asks first, then does it on Confirmed, or not on Unconfirm.
    Confirm(Confirm),
    Confirmed,
    Unconfirm,
    SetModel(Option<String>),
    /// Earlier lines of the conversation.
    Older,
    /// A tool's whole input and output shown or hidden.
    ToggleTool(String),
    Changes,
    Compact,
    Forget,
    Creating,
    /// The list of the computer's own sessions opened or closed, and one of
    /// them taken up by its Claude Code id.
    Taking,
    Take(String),
    /// The command that goes on with a session in a terminal at home,
    /// copied.
    CopyResume,
    NewName(String),
    /// A folder on the computer opened, to start a new session in it.
    Browse(String),
    NewMode(Mode),
    Create,
    // Settings.
    Code(String),
    Pair,
    Unpair,
    Name(String),
    Token(String),
    SaveToken,
    FolderField(String),
    AddFolder,
    RemoveFolder(usize),
    StartAgent,
    StopAgent,
    /// This computer's agent takes a pairing for ten minutes.
    OpenPairing,
    /// The device paired with this computer's agent is sent away.
    Revoke,
    CopyCode(String),
    Tick,
}

/// The panel's name, as the person chose it.
pub fn name(app_name: Option<&str>) -> String {
    app_name
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map_or_else(
            || yapfast_iced_kit::i18n::tr("Remote").into_owned(),
            str::to_owned,
        )
}

fn ask(app: &mut App, request: Request) {
    app.client.dispatch(Action::Remote(request));
}

/// Whether the agent answered lately.
fn online(heard: Option<u64>) -> bool {
    heard.is_some_and(|heard| {
        yapfast_core::yapfast_discord::remote::now_ms().saturating_sub(heard) < 120_000
    })
}

pub fn update(app: &mut App, event: Event) -> Task<Message> {
    let ui = &mut app.remote_ui;
    match event {
        Event::Open => {
            ui.open = true;
            ui.unlocked = false;
            ui.pin.clear();
            ui.wrong = false;
            return iced::widget::operation::focus(PIN);
        }
        Event::Close => ui.open = false,
        Event::Pin(pin) => {
            ui.pin = pin.chars().filter(char::is_ascii_digit).take(8).collect();
            ui.wrong = false;
        }
        Event::Unlock => {
            let pin = app.remote_ui.pin.clone();
            if pin.is_empty() {
                return Task::none();
            }
            if app.lock.attempt(&pin) == crate::app_lock::Attempt::Opened {
                let ui = &mut app.remote_ui;
                ui.unlocked = true;
                ui.pin.clear();
                ask(app, Request::State);
                if let Some(session) = app.remote_ui.selected.clone() {
                    ask(app, Request::History { session, skip: 0 });
                }
                return iced::widget::operation::focus(DRAFT);
            }
            let ui = &mut app.remote_ui;
            ui.pin.clear();
            ui.wrong = true;
        }
        Event::Refresh => ask(app, Request::State),
        Event::Select(session) => {
            ui.selected = Some(session.clone());
            ui.creating = false;
            ui.showing_changes = false;
            ui.confirming = None;
            ask(app, Request::History { session, skip: 0 });
            return iced::widget::operation::focus(DRAFT);
        }
        Event::Draft(text) => ui.draft = text,
        Event::Send => {
            let text = std::mem::take(&mut ui.draft);
            if let Some(session) = ui.selected.clone()
                && !text.trim().is_empty()
            {
                ask(app, Request::Prompt { session, text });
            }
        }
        Event::Interrupt
        | Event::Stop
        | Event::Forget
        | Event::Answer { .. }
        | Event::SetMode(_)
        | Event::SetModel(_)
        | Event::Older
        | Event::Changes
        | Event::Compact => {
            let Some(session) = ui.selected.clone() else {
                return Task::none();
            };
            let request = match event {
                Event::Interrupt => Request::Interrupt { session },
                Event::Stop => Request::Stop { session },
                Event::Answer { ask, allow, always } => Request::Answer {
                    session,
                    ask,
                    allow,
                    always,
                },
                Event::SetMode(mode) => Request::Mode { session, mode },
                Event::SetModel(model) => Request::Model { session, model },
                Event::Older => {
                    let shown = app
                        .client
                        .state()
                        .remote
                        .histories
                        .get(&session)
                        .map_or(0, Vec::len);
                    Request::History {
                        session,
                        skip: shown as u32,
                    }
                }
                Event::Changes => {
                    ui.showing_changes = !ui.showing_changes;
                    if !ui.showing_changes {
                        return Task::none();
                    }
                    Request::Changes { session }
                }
                Event::Compact => Request::Prompt {
                    session,
                    text: "/compact".into(),
                },
                _ => {
                    ui.selected = None;
                    Request::Forget { session }
                }
            };
            ask(app, request);
        }
        Event::Confirm(confirm) => ui.confirming = Some(confirm),
        Event::Unconfirm => ui.confirming = None,
        Event::Confirmed => {
            let event = match ui.confirming.take() {
                Some(Confirm::Always(ask)) => Event::Answer {
                    ask,
                    allow: true,
                    always: true,
                },
                Some(Confirm::Full) => Event::SetMode(Mode::Full),
                None => return Task::none(),
            };
            return update(app, event);
        }
        Event::ToggleTool(id) => {
            if !ui.open_tools.remove(&id) {
                ui.open_tools.insert(id);
            }
        }
        Event::Taking => {
            ui.taking = !ui.taking;
            ui.creating = false;
            if ui.taking {
                ask(app, Request::Recent);
            }
        }
        Event::Take(claude) => {
            ui.taking = false;
            if let Some(recent) = app
                .client
                .state()
                .remote
                .recent
                .iter()
                .find(|recent| recent.claude == claude)
                .cloned()
            {
                let name: String = recent.first.chars().take(32).collect();
                app.remote_ui.awaited = Some(recent.claude.clone());
                ask(
                    app,
                    Request::Adopt {
                        claude: recent.claude,
                        folder: recent.folder,
                        name,
                    },
                );
            }
        }
        Event::CopyResume => {
            let claude = ui.selected.as_deref().and_then(|id| {
                app.client
                    .state()
                    .remote
                    .sessions
                    .iter()
                    .find(|session| session.id == id)
                    .and_then(|session| session.claude.clone())
            });
            if let Some(claude) = claude {
                app.remote_ui.note = Some(("Copied: paste it in a terminal at home.", false));
                return iced::clipboard::write(format!("claude --resume {claude}"));
            }
        }
        Event::Creating => {
            ui.taking = false;
            ui.creating = !ui.creating;
            ui.new_name.clear();
            // The first allowed folder opens at once.
            if ui.creating && ui.new_path.is_none() {
                let first = app.client.state().remote.folders.first().cloned();
                if let Some(path) = first {
                    app.remote_ui.new_path = Some(path.clone());
                    ask(app, Request::Browse { path });
                }
            }
        }
        Event::NewName(name) => ui.new_name = name,
        Event::Browse(path) => {
            ui.new_path = Some(path.clone());
            ask(app, Request::Browse { path });
        }
        Event::NewMode(mode) => ui.new_mode = mode,
        Event::Create => {
            if let Some(folder) = app.remote_ui.new_path.clone() {
                let ui = &mut app.remote_ui;
                ui.creating = false;
                ui.awaited = Some(folder.clone());
                let request = Request::New {
                    folder,
                    name: std::mem::take(&mut ui.new_name),
                    mode: ui.new_mode,
                };
                ask(app, request);
            }
        }
        Event::Code(code) => ui.code = code,
        Event::Pair => {
            let code = std::mem::take(&mut ui.code);
            app.client.dispatch(Action::RemotePair(code));
        }
        Event::Unpair => app.client.dispatch(Action::RemoteUnpair),
        Event::Name(name) => {
            let name = name.chars().take(32).collect::<String>();
            crate::layout::store(app.client.root(), "remote_name", &name);
            app.layout.prefs.remote_name = Some(name);
        }
        Event::Token(token) => {
            ui.token = token.trim().to_owned();
            ui.note = None;
        }
        Event::SaveToken => {
            let token = std::mem::take(&mut ui.token);
            ui.note = Some(if agent::bot_id(&token).is_none() {
                ("That doesn't look like a bot token.", true)
            } else if keep_token(&token) {
                ("Bot token saved.", false)
            } else {
                ("The token couldn't be saved.", true)
            });
        }
        Event::FolderField(folder) => ui.folder = folder,
        Event::AddFolder => {
            let folder = std::mem::take(&mut ui.folder).trim().to_owned();
            if std::path::Path::new(&folder).is_dir() {
                let root = app.client.root().to_owned();
                let mut config = agent::read_config(&root);
                if !config.folders.contains(&folder) {
                    config.folders.push(folder);
                }
                let _ = agent::write_config(&root, &config);
                app.remote_ui.config = config;
                app.remote_ui.note =
                    Some(("Folder added. Restart the agent for it to see it.", false));
            } else {
                app.remote_ui.note = Some(("That folder doesn't exist on this computer.", true));
            }
        }
        Event::RemoveFolder(at) => {
            let root = app.client.root().to_owned();
            let mut config = agent::read_config(&root);
            if at < config.folders.len() {
                config.folders.remove(at);
                let _ = agent::write_config(&root, &config);
            }
            app.remote_ui.config = config;
        }
        Event::StartAgent => {
            crate::layout::store(app.client.root(), "agent_on", true);
            app.layout.prefs.agent_on = true;
            start_agent(app);
        }
        Event::StopAgent => {
            crate::layout::store(app.client.root(), "agent_on", false);
            app.layout.prefs.agent_on = false;
            agent::ask_stop(app.client.root());
        }
        Event::OpenPairing => {
            agent::ask_pairing(app.client.root());
            app.remote_ui.note = None;
        }
        Event::Revoke => {
            agent::ask_revoke(app.client.root());
            app.remote_ui.note = Some((
                "Access revoked: that device can't control this computer any more.",
                false,
            ));
        }
        Event::CopyCode(code) => return iced::clipboard::write(code),
        Event::Tick => {
            let root = app.client.root().to_owned();
            app.remote_ui.agent = agent::read_state(&root);
            app.remote_ui.config = agent::read_config(&root);
        }
    }
    Task::none()
}

#[cfg(not(test))]
fn keep_token(token: &str) -> bool {
    yapfast_core::yapfast_discord::token::set_discfast_secret(
        yapfast_core::yapfast_discord::remote::AGENT_TOKEN,
        Some(token),
    )
    .is_ok()
}

#[cfg(test)]
fn keep_token(_token: &str) -> bool {
    true
}

/// Starts this computer's agent, a `discfast --agent` of its own that goes
/// on when DiscFast closes, unless one runs already.
pub fn start_agent(app: &App) {
    #[cfg(not(test))]
    {
        let root = app.client.root().to_owned();
        let Ok(exe) = std::env::current_exe() else {
            return;
        };
        let mut command = std::process::Command::new(exe);
        command.arg("--agent").arg("--data-dir").arg(&root);
        // One left running by an older DiscFast gives way to this one's.
        if agent::read_state(&root).is_some_and(|state| agent::outdated(&state)) {
            command.arg("--replace");
        }
        command
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            // No console, and its own group, so it outlives this window.
            command.creation_flags(0x0800_0000 | 0x0000_0200 | 0x0000_0008);
        }
        if let Err(error) = command.spawn() {
            tracing::warn!(%error, "could not start the remote control's agent");
        }
    }
    #[cfg(test)]
    let _ = app;
}

/// The notifications due since the last look: a session that finished,
/// failed or asks to be allowed something, unless the panel shows it.
pub fn due(app: &mut App) -> Vec<yapfast_core::chat::Alert> {
    let remote = &app.client.state().remote;
    let ui = &mut app.remote_ui;
    let title = name(app.layout.prefs.remote_name.as_deref());
    let mut alerts = Vec::new();
    let mut now = std::collections::HashMap::with_capacity(remote.sessions.len());
    for session in &remote.sessions {
        let showing = ui.open && ui.unlocked && ui.selected.as_deref() == Some(&session.id);
        if let Some(&(status, asks)) = ui.seen.get(&session.id)
            && !showing
        {
            let said = if session.asks.len() > asks {
                session
                    .asks
                    .last()
                    .map(|ask| format!("It wants to use {}", ask.tool))
            } else if status != session.status {
                match session.status {
                    Status::Idle if status == Status::Working => Some("It finished.".to_owned()),
                    Status::Failed => Some("It failed.".to_owned()),
                    _ => None,
                }
            } else {
                None
            };
            if let Some(said) = said {
                alerts.push(yapfast_core::chat::Alert {
                    room: String::new(),
                    title: format!("{title} · {}", session.name),
                    body: yapfast_iced_kit::i18n::tr(&said).into_owned(),
                    picture: None,
                    call: false,
                    mention: false,
                    quiet: false,
                    volume: None,
                    plugin: None,
                });
            }
        }
        now.insert(session.id.clone(), (session.status, session.asks.len()));
    }
    // A session just started or taken up opens, with its conversation.
    if let Some(awaited) = ui.awaited.clone()
        && let Some(found) = remote.sessions.iter().find(|session| {
            session.claude.as_deref() == Some(&awaited)
                || (!ui.seen.contains_key(&session.id) && session.folder == awaited)
        })
    {
        let session = found.id.clone();
        ui.awaited = None;
        ui.selected = Some(session.clone());
        ui.showing_changes = false;
        app.client
            .dispatch(Action::Remote(Request::History { session, skip: 0 }));
    }
    app.remote_ui.seen = now;
    alerts
}

/// The tick that reads the agent's state while its card can show.
pub fn subscription(app: &App) -> Option<iced::Subscription<Message>> {
    let watching = app.win.settings.is_open()
        && app.win.settings_section == crate::settings::Section::DiscFastPlus;
    watching
        .then(|| iced::time::every(Duration::from_secs(2)).map(|_| Message::Remote(Event::Tick)))
}

fn status_words(status: Status) -> (&'static str, &'static str) {
    match status {
        Status::Idle => ("●", "Ready"),
        Status::Working => ("●", "Working…"),
        Status::Blocked => ("●", "Needs your permission"),
        Status::Stopped => ("●", "Stopped"),
        Status::Failed => ("●", "Failed"),
    }
}

/// The panel over the window, while it's open.
pub fn view<'a>(cx: Ctx<'a>) -> Option<Element<'a, Message>> {
    let ui = cx.remote_ui;
    if !ui.open {
        return None;
    }
    let theme = cx.look.theme;
    let remote = &cx.state.remote;
    let title = name(cx.layout.prefs.remote_name.as_deref());
    let close = cx
        .look
        .icon_button(Icon::X, "Close", Message::Remote(Event::Close));
    let width = (cx.look.window.width - 48.0).clamp(320.0, 980.0);
    let height = (cx.look.window.height - 96.0).clamp(320.0, 760.0);
    let body: Element<'a, Message> = if !cx.lock.set() {
        column![
            row![
                text(title)
                    .size(20)
                    .font(BOLD)
                    .color(theme.text)
                    .width(Length::Fill),
                close
            ]
            .align_y(Alignment::Center),
            text("Set a PIN in Settings → DiscFast+ → PIN lock first: it guards this panel.")
                .size(14)
                .color(theme.secondary),
        ]
        .spacing(14)
        .padding(24)
        .into()
    } else if !ui.unlocked {
        let mut pin = field(theme, PIN, "Your PIN", &ui.pin, true, true)
            .on_input(|pin| Message::Remote(Event::Pin(pin)))
            .on_submit(Message::Remote(Event::Unlock))
            .width(220);
        pin = pin.size(18);
        let mut lock = column![
            cx.look.glyph(Icon::Bot, 40, theme.accent).boxed(40),
            text(title.clone()).size(20).font(BOLD).color(theme.text),
            text("Enter your PIN").size(14).color(theme.muted),
            pin,
        ]
        .spacing(12)
        .align_x(Alignment::Center);
        if cx.lock.waits() {
            // The lock screen's wait, counted down.
            let (until, danger) = (cx.lock.waits_until(), theme.danger);
            lock = lock.push(
                crate::widgets::live_text(Duration::from_secs(1), move || {
                    let left = until.saturating_sub(yapfast_core::clock::now_ms() / 1000);
                    yapfast_iced_kit::i18n::tr(&format!(
                        "Too many tries. Wait {}:{:02}.",
                        left / 60,
                        left % 60
                    ))
                    .into_owned()
                })
                .ink(move || danger)
                .size(13),
            );
        } else if ui.wrong {
            lock = lock.push(text("Wrong PIN.").size(13).color(theme.danger));
        }
        column![
            row![Space::new().width(Length::Fill), close],
            container(lock).center(Length::Fill)
        ]
        .padding(16)
        .height(height)
        .into()
    } else if !remote.paired {
        column![
            row![
                text(title)
                    .size(20)
                    .font(BOLD)
                    .color(theme.text)
                    .width(Length::Fill),
                close
            ]
            .align_y(Alignment::Center),
            text(
                "Not paired yet: pair with your computer's agent in Settings → DiscFast+ → Remote."
            )
            .size(14)
            .color(theme.secondary),
        ]
        .spacing(14)
        .padding(24)
        .into()
    } else {
        unlocked(cx, title, close.into(), height)
    };
    Some(crate::dialog::dialog(
        theme,
        container(body).height(height).into(),
        width,
        Message::Remote(Event::Close),
    ))
}

fn unlocked<'a>(
    cx: Ctx<'a>,
    title: String,
    close: Element<'a, Message>,
    height: f32,
) -> Element<'a, Message> {
    let theme = cx.look.theme;
    let ui = cx.remote_ui;
    let remote = &cx.state.remote;
    let on = online(remote.heard);
    let head = row![
        cx.look.glyph(Icon::Bot, 22, theme.accent).boxed(22),
        text(title).size(18).font(BOLD).color(theme.text),
        text(if remote.computer.is_empty() {
            String::new()
        } else {
            format!("· {}", remote.computer)
        })
        .size(14)
        .color(theme.secondary),
        text(if on {
            "● online"
        } else {
            "○ waiting for an answer"
        })
        .size(12)
        .color(if on { theme.live } else { theme.muted }),
        Space::new().width(Length::Fill),
        cx.look
            .icon_button(Icon::Refresh, "Refresh", Message::Remote(Event::Refresh)),
        close,
    ]
    .spacing(10)
    .align_y(Alignment::Center);
    // The sessions.
    let mut list = column![].spacing(4);
    for session in &remote.sessions {
        list = list.push(session_row(
            cx,
            session,
            ui.selected.as_deref() == Some(&session.id),
        ));
    }
    if remote.sessions.is_empty() {
        list = list.push(text("No sessions yet.").size(13).color(theme.muted));
    }
    let new = pill(
        cx,
        "New session",
        ui.creating,
        Message::Remote(Event::Creating),
    );
    let take = pill(
        cx,
        "Take up one from home",
        ui.taking,
        Message::Remote(Event::Taking),
    );
    let mut side = column![
        row![new, take].spacing(4),
        scrollable(list).height(Length::Fill)
    ]
    .spacing(10);
    if ui.creating {
        side = side.push(new_form(cx));
    }
    if ui.taking {
        side = side.push(recent_list(cx));
    }
    let side = container(side).width(280).height(Length::Fill);
    // The conversation.
    let talk: Element<'a, Message> = match ui
        .selected
        .as_deref()
        .and_then(|id| remote.sessions.iter().find(|session| session.id == id))
    {
        Some(session) => conversation(cx, session),
        None => container(
            text("Choose a session, or start a new one.")
                .size(14)
                .color(theme.muted),
        )
        .center(Length::Fill)
        .into(),
    };
    let mut body = column![head].spacing(12);
    if let Some(problem) = &remote.problem {
        body = body.push(crate::form::error(theme, problem.clone()));
    }
    body.push(row![side, talk].spacing(16).height(Length::Fill))
        .padding(18)
        .height(height)
        .into()
}

fn session_row<'a>(cx: Ctx<'a>, session: &'a Session, selected: bool) -> Element<'a, Message> {
    let theme = cx.look.theme;
    let (mark, words) = status_words(session.status);
    let ink = match session.status {
        Status::Working => theme.accent,
        Status::Blocked => theme.danger,
        Status::Failed => theme.danger,
        _ => theme.muted,
    };
    let ground = if selected { theme.active } else { theme.panel };
    button(
        column![
            row![
                text(mark).size(12).color(ink),
                text(session.name.as_str())
                    .size(14)
                    .font(BOLD)
                    .color(theme.text),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
            text(words).size(12).color(ink),
        ]
        .spacing(2),
    )
    .width(Length::Fill)
    .padding([8, 10])
    .style(move |_, _| button::Style {
        background: Some(ground.into()),
        border: crate::style::round(8.0),
        ..button::Style::default()
    })
    .on_press(Message::Remote(Event::Select(session.id.clone())))
    .into()
}

/// The computer's own recent sessions, to take one up: its first
/// instruction and folder.
fn recent_list<'a>(cx: Ctx<'a>) -> Element<'a, Message> {
    let theme = cx.look.theme;
    let recent = &cx.state.remote.recent;
    let mut list = column![
        text("Sessions started on your computer. Close it there first.")
            .size(12)
            .color(theme.muted)
    ]
    .spacing(6);
    if recent.is_empty() {
        list = list.push(
            text("None in the allowed folders.")
                .size(13)
                .color(theme.muted),
        );
    }
    for session in recent {
        list = list.push(
            button(
                column![
                    iced::widget::Text::raw(session.first.clone())
                        .size(13)
                        .color(theme.text),
                    iced::widget::Text::raw(session.folder.clone())
                        .size(11)
                        .color(theme.muted),
                ]
                .spacing(2),
            )
            .width(Length::Fill)
            .padding([6, 8])
            .style({
                let ground = theme.panel;
                move |_, _| button::Style {
                    background: Some(ground.into()),
                    border: crate::style::round(8.0),
                    ..button::Style::default()
                }
            })
            .on_press(Message::Remote(Event::Take(session.claude.clone()))),
        );
    }
    container(scrollable(list).height(Length::Fixed(260.0)))
        .padding(10)
        .style({
            let raised = theme.raised;
            move |_| rounded(raised, 10)
        })
        .into()
}

/// One line of the folder browser: an icon, the name and, for a folder
/// to open, a chevron; lit under the pointer.
fn folder_line<'a>(
    cx: Ctx<'a>,
    icon: Icon,
    name: String,
    opens: bool,
    path: String,
) -> Element<'a, Message> {
    let theme = cx.look.theme;
    let mut line = row![
        cx.look
            .glyph(icon, 16, if opens { theme.accent } else { theme.secondary })
            .boxed(16),
        iced::widget::Text::raw(name)
            .size(13)
            .color(theme.text)
            .wrapping(iced::widget::text::Wrapping::None)
            .width(Length::Fill),
    ]
    .spacing(10)
    .align_y(Alignment::Center);
    if opens {
        line = line.push(cx.look.glyph(Icon::ChevronRight, 14, theme.muted).boxed(14));
    }
    let hover = theme.raised;
    button(line)
        .width(Length::Fill)
        .padding([7, 10])
        .style(move |_, status| button::Style {
            background: matches!(status, button::Status::Hovered | button::Status::Pressed)
                .then(|| hover.into()),
            border: crate::style::round(8.0),
            ..button::Style::default()
        })
        .on_press(Message::Remote(Event::Browse(path)))
        .into()
}

/// The folder browsed, as steps from its allowed folder down, each of
/// which opens it: the allowed folder whole, then one name each.
fn breadcrumb<'a>(cx: Ctx<'a>, root: &str, path: &str) -> Element<'a, Message> {
    let theme = cx.look.theme;
    let separator = separator(path);
    let mut steps = vec![(root.trim_end_matches(separator).to_owned(), root.to_owned())];
    let mut at = root.to_owned();
    for name in path[root.len().min(path.len())..]
        .split(separator)
        .filter(|name| !name.is_empty())
    {
        at = child(&at, name);
        steps.push((name.to_owned(), at.clone()));
    }
    let last = steps.len() - 1;
    let mut trail = row![].spacing(2).align_y(Alignment::Center);
    for (index, (name, path)) in steps.into_iter().enumerate() {
        if index > 0 {
            trail = trail.push(cx.look.glyph(Icon::ChevronRight, 12, theme.muted).boxed(12));
        }
        let here = index == last;
        let step = iced::widget::Text::raw(name)
            .size(12)
            .font(if here { BOLD } else { iced::Font::DEFAULT })
            .color(if here { theme.accent } else { theme.secondary });
        trail = trail.push(
            mouse_area(container(step).padding([2, 4]))
                .on_press(Message::Remote(Event::Browse(path)))
                .interaction(iced::mouse::Interaction::Pointer),
        );
    }
    trail.wrap().into()
}

/// The computer's separator, which may not be this one's.
fn separator(path: &str) -> char {
    if path.contains('\\') { '\\' } else { '/' }
}

/// `path` with `name` inside it, written as the computer writes paths.
fn child(path: &str, name: &str) -> String {
    let separator = separator(path);
    let mut joined = path.trim_end_matches(separator).to_owned();
    joined.push(separator);
    joined.push_str(name);
    joined
}

/// The folder holding `path`, keeping a drive's or the root's separator.
fn parent(path: &str) -> Option<String> {
    let separator = separator(path);
    let trimmed = path.trim_end_matches(separator);
    let at = trimmed.rfind(separator)?;
    let up = &trimmed[..at];
    Some(if up.is_empty() || up.ends_with(':') {
        format!("{up}{separator}")
    } else {
        up.to_owned()
    })
}

fn new_form<'a>(cx: Ctx<'a>) -> Element<'a, Message> {
    let theme = cx.look.theme;
    let ui = cx.remote_ui;
    let remote = &cx.state.remote;
    let mut folders = column![text("Folder").size(12).color(theme.muted)].spacing(6);
    // Several allowed folders: one chip each, the one browsed lit.
    if remote.folders.len() > 1 {
        let mut roots = row![].spacing(6);
        for root in &remote.folders {
            let inside = ui
                .new_path
                .as_deref()
                .is_some_and(|path| path.starts_with(root.as_str()));
            roots = roots.push(action(
                theme,
                root.as_str(),
                if inside { Kind::Primary } else { Kind::Ghost },
                Some(Message::Remote(Event::Browse(root.clone()))),
            ));
        }
        folders = folders.push(roots.wrap());
    }
    let root = ui.new_path.as_deref().and_then(|path| {
        remote
            .folders
            .iter()
            .filter(|root| path.starts_with(root.as_str()))
            .max_by_key(|root| root.len())
    });
    if let (Some(path), Some(root)) = (ui.new_path.as_deref(), root) {
        let mut inside = column![].spacing(2);
        if path.len() > root.len()
            && let Some(up) = parent(path)
        {
            inside = inside.push(folder_line(
                cx,
                Icon::ArrowLeft,
                yapfast_iced_kit::i18n::tr("Back").into_owned(),
                false,
                up,
            ));
        }
        match &remote.browsed {
            Some((browsed, names)) if browsed == path => {
                for name in names {
                    inside = inside.push(folder_line(
                        cx,
                        Icon::Folder,
                        name.clone(),
                        true,
                        child(path, name),
                    ));
                }
                if names.is_empty() {
                    inside = inside.push(
                        container(text("No folders inside.").size(12).color(theme.muted))
                            .padding([8, 10]),
                    );
                }
            }
            _ => {
                inside = inside
                    .push(container(text("Loading…").size(12).color(theme.muted)).padding([8, 10]))
            }
        }
        let ground = theme.panel;
        folders = folders.push(
            container(
                column![
                    container(breadcrumb(cx, root, path)).padding([8, 8]),
                    scrollable(container(inside).padding([0, 4])).height(Length::Fixed(200.0)),
                ]
                .spacing(2),
            )
            .padding(Padding::ZERO.bottom(6))
            .style(move |_| rounded(ground, 10)),
        );
        let name = path
            .trim_end_matches(separator(path))
            .rsplit(separator(path))
            .next()
            .unwrap_or(path)
            .to_owned();
        folders = folders.push(
            row![
                cx.look.glyph(Icon::Check, 14, theme.accent).boxed(14),
                iced::widget::Text::raw(
                    yapfast_iced_kit::i18n::tr("It starts in {}").replace("{}", &name)
                )
                .size(12)
                .color(theme.secondary),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        );
    }
    if remote.folders.is_empty() {
        folders = folders.push(
            text("The agent allows no folder yet.")
                .size(13)
                .color(theme.danger),
        );
    }
    let mut modes = row![].spacing(4);
    for (mode, words) in [
        (Mode::Plan, "Read only"),
        (Mode::Ask, "Ask first"),
        (Mode::Edit, "Edit files"),
        (Mode::Full, "Everything"),
    ] {
        modes = modes.push(pill(
            cx,
            words,
            ui.new_mode == mode,
            Message::Remote(Event::NewMode(mode)),
        ));
    }
    let modes = modes.wrap().vertical_spacing(4);
    let modes: Element<'a, Message> = if ui.new_mode == Mode::Full {
        column![
            modes,
            text("It will run any command without asking.")
                .size(12)
                .color(theme.danger)
        ]
        .spacing(6)
        .into()
    } else {
        modes.into()
    };
    container(
        column![
            field(
                theme,
                "remote-new-name",
                "Name (optional)",
                &ui.new_name,
                false,
                true
            )
            .on_input(|name| Message::Remote(Event::NewName(name))),
            folders,
            text("What it may do").size(12).color(theme.muted),
            modes,
            action(
                theme,
                "Start",
                Kind::Primary,
                ui.new_path
                    .is_some()
                    .then_some(Message::Remote(Event::Create)),
            ),
        ]
        .spacing(8),
    )
    .padding(10)
    .style({
        let raised = theme.raised;
        move |_| rounded(raised, 10)
    })
    .into()
}

fn conversation<'a>(cx: Ctx<'a>, session: &'a Session) -> Element<'a, Message> {
    let theme = cx.look.theme;
    let ui = cx.remote_ui;
    let remote = &cx.state.remote;
    let history = remote.histories.get(&session.id);
    // What each tool gave back, beside the tool.
    let outputs: std::collections::HashMap<&str, (&str, bool)> = history
        .into_iter()
        .flatten()
        .filter_map(|entry| match entry {
            Entry::Output { id, text, failed } => Some((id.as_str(), (text.as_str(), *failed))),
            _ => None,
        })
        .collect();
    let mut lines = column![].spacing(8);
    if remote.more.contains(&session.id) {
        lines = lines.push(
            container(action(
                theme,
                "Show earlier messages",
                Kind::Ghost,
                Some(Message::Remote(Event::Older)),
            ))
            .center_x(Length::Fill),
        );
    }
    for entry in history.into_iter().flatten() {
        if let Some(line) = entry_line(cx, entry, &outputs) {
            lines = lines.push(line);
        }
    }
    let working = matches!(session.status, Status::Working | Status::Blocked);
    // The folder, what it does now, and how full its context is.
    let mut about = row![text(session.folder.as_str()).size(12).color(theme.muted)]
        .spacing(10)
        .align_y(Alignment::Center);
    if let Some(doing) = &session.doing {
        about = about.push(
            container(
                iced::widget::Text::raw(doing.clone())
                    .size(12)
                    .color(theme.accent)
                    .wrapping(iced::widget::text::Wrapping::None),
            )
            .clip(true)
            .width(Length::Fill),
        );
    } else {
        about = about.push(Space::new().width(Length::Fill));
    }
    if session.context > 0 {
        let percent = (session.context * 100 / CONTEXT).min(100);
        about = about.push(
            text(yapfast_iced_kit::i18n::tr(&format!("Context {percent}%")).into_owned())
                .size(12)
                .color(if percent > 80 {
                    theme.danger
                } else {
                    theme.muted
                }),
        );
    }
    // What can be done with it.
    let mut actions = row![].spacing(4).align_y(Alignment::Center);
    for (mode, words) in [
        (Mode::Plan, "Read only"),
        (Mode::Ask, "Ask first"),
        (Mode::Edit, "Edit files"),
        (Mode::Full, "Everything"),
    ] {
        let event = if mode == Mode::Full && session.mode != Mode::Full {
            Event::Confirm(Confirm::Full)
        } else {
            Event::SetMode(mode)
        };
        actions = actions.push(pill(
            cx,
            words,
            session.mode == mode,
            Message::Remote(event),
        ));
    }
    actions = actions.push(Space::new().width(10));
    for (model, words) in [
        (None, "Auto"),
        (Some("opus"), "Opus"),
        (Some("sonnet"), "Sonnet"),
        (Some("haiku"), "Haiku"),
    ] {
        actions = actions.push(pill(
            cx,
            words,
            session.model.as_deref() == model,
            Message::Remote(Event::SetModel(model.map(str::to_owned))),
        ));
    }
    let mut tools = row![].spacing(4).align_y(Alignment::Center);
    tools = tools.push(pill(
        cx,
        "Changes",
        ui.showing_changes,
        Message::Remote(Event::Changes),
    ));
    tools = tools.push(pill(
        cx,
        "Compact the conversation",
        false,
        (!working).then_some(Message::Remote(Event::Compact)),
    ));
    if session.claude.is_some() {
        tools = tools.push(pill(
            cx,
            "Continue at home",
            false,
            Message::Remote(Event::CopyResume),
        ));
    }
    if session.live {
        tools = tools.push(pill(
            cx,
            "Close Claude Code",
            false,
            (!working).then_some(Message::Remote(Event::Stop)),
        ));
    }
    tools = tools.push(pill(
        cx,
        "Forget",
        false,
        (!working).then_some(Message::Remote(Event::Forget)),
    ));
    let mut top = column![about, actions.wrap(), tools.wrap()].spacing(8);
    if session.at_home {
        top = top.push(banner(
            cx,
            "It's in use in a terminal on your computer. What you send here goes on from there.",
        ));
    } else if !online(remote.heard) {
        top = top.push(banner(
            cx,
            "Your computer isn't answering: what you send waits until it's back.",
        ));
    }
    if !session.todos.is_empty() {
        top = top.push(todos(cx, session));
    }
    if ui.showing_changes {
        let changes = remote.changes.get(&session.id).map_or_else(
            || yapfast_iced_kit::i18n::tr("Loading…").into_owned(),
            Clone::clone,
        );
        // The agent's own words, when git wasn't there, read in Spanish.
        let changes = yapfast_iced_kit::i18n::tr(&changes).into_owned();
        top = top.push(code_box(cx, changes, 160.0));
    }
    let mut foot = column![].spacing(8);
    if let Some(confirming) = &ui.confirming {
        foot = foot.push(confirm_card(cx, confirming));
    }
    for ask in &session.asks {
        foot = foot.push(ask_card(cx, ask));
    }
    let mut draft = field(
        theme,
        DRAFT,
        if working {
            "Tell it more: it reads it while it works"
        } else {
            "Tell it what to do"
        },
        &ui.draft,
        false,
        true,
    )
    .width(Length::Fill)
    .on_input(|text| Message::Remote(Event::Draft(text)))
    .on_submit(Message::Remote(Event::Send));
    draft = draft.size(15);
    let send = cx
        .look
        .icon_button(Icon::Send, "Send", Message::Remote(Event::Send));
    let mut composer = row![draft].spacing(8).align_y(Alignment::Center);
    if working {
        composer = composer.push(action(
            theme,
            "Interrupt",
            Kind::Danger,
            Some(Message::Remote(Event::Interrupt)),
        ));
    }
    foot = foot.push(composer.push(send));
    column![
        top,
        container(
            scrollable(
                container(lines)
                    .width(Length::Fill)
                    .padding(Padding::ZERO.right(12))
            )
            .width(Length::Fill)
            .anchor_bottom()
            .height(Length::Fill)
        )
        .padding(12)
        .width(Length::Fill)
        .height(Length::Fill)
        .style({
            let ground = theme.chat;
            move |_| rounded(ground, 10)
        }),
        foot,
    ]
    .spacing(10)
    .width(Length::Fill)
    .into()
}

/// Claude Code's context, in tokens, which its conversation fills.
const CONTEXT: u64 = 200_000;

/// A small choice, lit while chosen; faded when it can't be pressed.
fn pill<'a>(
    cx: Ctx<'a>,
    words: &'static str,
    on: bool,
    message: impl Into<Option<Message>>,
) -> Element<'a, Message> {
    let theme = cx.look.theme;
    let message = message.into();
    let (ground, ink) = if on {
        (theme.accent, theme.panel)
    } else if message.is_some() {
        (theme.panel, theme.secondary)
    } else {
        (theme.panel, theme.muted)
    };
    let mut pill = button(text(words).size(12).color(ink))
        .padding([4, 10])
        .style(move |_, status| button::Style {
            background: Some(
                if !on && matches!(status, button::Status::Hovered) {
                    theme_hover(ground)
                } else {
                    ground
                }
                .into(),
            ),
            border: crate::style::round(12.0),
            ..button::Style::default()
        });
    if let Some(message) = message {
        pill = pill.on_press(message);
    }
    pill.into()
}

/// A ground a little lighter, under the pointer.
fn theme_hover(ground: iced::Color) -> iced::Color {
    iced::Color {
        r: (ground.r + 0.06).min(1.0),
        g: (ground.g + 0.06).min(1.0),
        b: (ground.b + 0.06).min(1.0),
        a: ground.a,
    }
}

/// A line that warns, above the conversation.
fn banner<'a>(cx: Ctx<'a>, words: &'static str) -> Element<'a, Message> {
    let theme = cx.look.theme;
    container(
        row![
            cx.look
                .glyph(Icon::CircleInfoFilled, 14, theme.accent)
                .boxed(14),
            text(words).size(12).color(theme.secondary),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    )
    .padding([6, 10])
    .width(Length::Fill)
    .style({
        let ground = theme.raised;
        move |_| rounded(ground, 8)
    })
    .into()
}

/// Its task list: done, at work and to do.
fn todos<'a>(cx: Ctx<'a>, session: &'a Session) -> Element<'a, Message> {
    let theme = cx.look.theme;
    let mut list = column![].spacing(3);
    for todo in &session.todos {
        let (icon, ink) = match todo.state.as_str() {
            "completed" => (Icon::Check, theme.muted),
            "in_progress" => (Icon::ChevronRight, theme.accent),
            _ => (Icon::Minus, theme.secondary),
        };
        list = list.push(
            row![
                cx.look.glyph(icon, 12, ink).boxed(12),
                iced::widget::Text::raw(todo.text.clone())
                    .size(12)
                    .color(ink),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        );
    }
    container(scrollable(list).height(Length::Shrink))
        .max_height(130.0)
        .padding([8, 12])
        .width(Length::Fill)
        .style({
            let ground = theme.raised;
            move |_| rounded(ground, 8)
        })
        .into()
}

/// Text as a program wrote it: in monospace, on a dark ground, scrolling
/// past `height`.
fn code_box<'a>(cx: Ctx<'a>, words: String, height: f32) -> Element<'a, Message> {
    let theme = cx.look.theme;
    container(
        scrollable(
            container(
                iced::widget::Text::raw(words)
                    .size(12)
                    .font(iced::Font::MONOSPACE)
                    .color(theme.secondary),
            )
            .padding(Padding::ZERO.right(10)),
        )
        .height(Length::Shrink),
    )
    .max_height(height)
    .padding([8, 10])
    .width(Length::Fill)
    .style({
        let ground = theme.panel;
        move |_| rounded(ground, 8)
    })
    .into()
}

/// What gives more away, said plainly before it's done.
fn confirm_card<'a>(cx: Ctx<'a>, confirming: &Confirm) -> Element<'a, Message> {
    let theme = cx.look.theme;
    let (said, yes) = match confirming {
        Confirm::Always(_) => (
            "It won't ask again for this in the session. Allow it always?",
            "Yes, always",
        ),
        Confirm::Full => (
            "Everything: it runs any command on your computer without asking, outside the allowed folders too.",
            "Yes, everything",
        ),
    };
    container(
        column![
            row![
                cx.look
                    .glyph(Icon::TriangleAlert, 16, theme.danger)
                    .boxed(16),
                text(said).size(13).color(theme.text).width(Length::Fill),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
            row![
                Space::new().width(Length::Fill),
                action(
                    theme,
                    "Cancel",
                    Kind::Ghost,
                    Some(Message::Remote(Event::Unconfirm))
                ),
                action(
                    theme,
                    yes,
                    Kind::Danger,
                    Some(Message::Remote(Event::Confirmed))
                ),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        ]
        .spacing(10),
    )
    .padding(12)
    .width(Length::Fill)
    .style({
        let (ground, edge) = (theme.raised, theme.danger);
        move |_| iced::widget::container::Style {
            background: Some(ground.into()),
            border: iced::Border {
                color: edge,
                width: 1.0,
                radius: 10.0.into(),
            },
            ..Default::default()
        }
    })
    .into()
}

/// What it asks to be allowed, and the three answers.
fn ask_card<'a>(cx: Ctx<'a>, ask: &'a Ask) -> Element<'a, Message> {
    let theme = cx.look.theme;
    let answer = |allow, always| {
        Some(Message::Remote(Event::Answer {
            ask: ask.id.clone(),
            allow,
            always,
        }))
    };
    let mut card = column![
        row![
            cx.look.glyph(Icon::Shield, 16, theme.accent).boxed(16),
            text(yapfast_iced_kit::i18n::tr(&format!("It wants to use {}", ask.tool)).into_owned())
                .size(14)
                .font(BOLD)
                .color(theme.text),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    ]
    .spacing(8);
    if !ask.detail.is_empty() {
        card = card.push(
            iced::widget::Text::raw(ask.detail.clone())
                .size(12)
                .color(theme.secondary),
        );
    }
    if !ask.body.is_empty() && ask.body != ask.detail {
        card = card.push(code_box(cx, ask.body.clone(), 150.0));
    }
    card = card.push(
        row![
            action(theme, "Allow", Kind::Primary, answer(true, false)),
            action(
                theme,
                "Always in this session",
                Kind::Plain,
                Some(Message::Remote(Event::Confirm(Confirm::Always(
                    ask.id.clone()
                )))),
            ),
            Space::new().width(Length::Fill),
            action(theme, "Refuse", Kind::Danger, answer(false, false)),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    );
    container(card)
        .padding(12)
        .width(Length::Fill)
        .style({
            let (ground, edge) = (theme.raised, theme.accent);
            move |_| iced::widget::container::Style {
                background: Some(ground.into()),
                border: iced::Border {
                    color: edge,
                    width: 1.0,
                    radius: 10.0.into(),
                },
                ..Default::default()
            }
        })
        .into()
}

fn entry_line<'a>(
    cx: Ctx<'a>,
    entry: &'a Entry,
    outputs: &std::collections::HashMap<&str, (&'a str, bool)>,
) -> Option<Element<'a, Message>> {
    let theme = cx.look.theme;
    let size = crate::message::text_size(cx);
    // People's and Claude's words go as written, never through the
    // interface's translation.
    let raw = |words: &str, ink| {
        iced::widget::Text::raw(words.to_owned())
            .size(size)
            .color(ink)
    };
    Some(match entry {
        Entry::You { text: words } => column![
            text("You").size(12).font(BOLD).color(theme.accent),
            raw(words, theme.text)
        ]
        .spacing(2)
        .into(),
        Entry::Text { text: words } => raw(words, theme.text).into(),
        Entry::Tool {
            id,
            name,
            detail,
            body,
        } => {
            let output = outputs.get(id.as_str()).copied();
            let failed = output.is_some_and(|(_, failed)| failed);
            let open = cx.remote_ui.open_tools.contains(id);
            let has_more = !body.is_empty() || output.is_some_and(|(text, _)| !text.is_empty());
            let ink = if failed { theme.danger } else { theme.muted };
            let mut head = row![
                cx.look
                    .glyph(if failed { Icon::X } else { Icon::Settings }, 12, ink)
                    .boxed(12),
                container(
                    iced::widget::Text::raw(if detail.is_empty() {
                        name.clone()
                    } else {
                        format!("{name} · {detail}")
                    })
                    .size(12)
                    .color(ink)
                    .wrapping(iced::widget::text::Wrapping::None),
                )
                .clip(true)
                .width(Length::Fill),
            ]
            .spacing(6)
            .align_y(Alignment::Center);
            if has_more {
                head = head.push(
                    cx.look
                        .glyph(
                            if open {
                                Icon::ChevronDown
                            } else {
                                Icon::ChevronRight
                            },
                            12,
                            theme.muted,
                        )
                        .boxed(12),
                );
            }
            let head: Element<'a, Message> = if has_more && !id.is_empty() {
                mouse_area(head)
                    .on_press(Message::Remote(Event::ToggleTool(id.clone())))
                    .interaction(iced::mouse::Interaction::Pointer)
                    .into()
            } else {
                head.into()
            };
            let mut tool = column![head].spacing(4);
            if open {
                if !body.is_empty() {
                    tool = tool.push(code_box(cx, body.clone(), 220.0));
                }
                if let Some((output, _)) = output.filter(|(text, _)| !text.is_empty()) {
                    tool = tool.push(code_box(cx, output.to_owned(), 220.0));
                }
            }
            tool.into()
        }
        // Shown with its tool.
        Entry::Output { .. } => return None,
        Entry::Done { seconds } => {
            text(yapfast_iced_kit::i18n::tr(&format!("Done in {seconds} s")).into_owned())
                .size(12)
                .color(theme.muted)
                .into()
        }
        Entry::Note { text: words } => text(words.as_str()).size(12).color(theme.muted).into(),
        Entry::Error { text: words } => raw(words, theme.danger).into(),
    })
}

/// Settings → DiscFast+'s Remote card: pairing with the home computer, the
/// panel's name, and this computer's own agent.
pub fn settings<'a>(cx: &Ctx<'a>) -> Element<'a, Message> {
    let theme = cx.look.theme;
    let ui = cx.remote_ui;
    let remote = &cx.state.remote;
    let small = |words: String, ink| text(words).size(13).color(ink);
    // Controlling the home computer.
    let mut control = column![
        text("Control your computer")
            .size(14)
            .font(BOLD)
            .color(theme.text)
    ]
    .spacing(8);
    if remote.paired {
        control = control.push(
            row![
                small(
                    if remote.computer.is_empty() {
                        yapfast_iced_kit::i18n::tr("Paired.").into_owned()
                    } else {
                        yapfast_iced_kit::i18n::tr(&format!("Paired with {}.", remote.computer))
                            .into_owned()
                    },
                    theme.live,
                ),
                Space::new().width(Length::Fill),
                action(
                    theme,
                    "Unpair",
                    Kind::Ghost,
                    Some(Message::Remote(Event::Unpair))
                ),
            ]
            .align_y(Alignment::Center),
        );
    } else {
        control = control.push(
            row![
                field(
                    theme,
                    "remote-code",
                    "Pairing code from the agent",
                    &ui.code,
                    false,
                    !remote.pairing
                )
                .on_input(|code| Message::Remote(Event::Code(code)))
                .on_submit(Message::Remote(Event::Pair))
                .width(Length::Fill),
                action(
                    theme,
                    if remote.pairing { "Pairing…" } else { "Pair" },
                    Kind::Primary,
                    (!remote.pairing).then_some(Message::Remote(Event::Pair)),
                ),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        );
    }
    if let Some(problem) = &remote.problem {
        control = control.push(crate::form::error(theme, problem.clone()));
    }
    control = control.push(
        row![
            small(
                yapfast_iced_kit::i18n::tr("Panel name").into_owned(),
                theme.secondary
            ),
            field(
                theme,
                "remote-name",
                "Remote",
                cx.layout.prefs.remote_name.as_deref().unwrap_or_default(),
                false,
                true,
            )
            .on_input(|name| Message::Remote(Event::Name(name)))
            .width(220),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    );
    // This computer's agent.
    let config = &ui.config;
    let state = ui.agent.clone();
    let running = state
        .as_ref()
        .is_some_and(|state| matches!(state.state.as_str(), "online" | "starting"));
    let mut host = column![
        text("This computer (agent)")
            .size(14)
            .font(BOLD)
            .color(theme.text)
    ]
    .spacing(8);
    host = host.push(small(
        yapfast_iced_kit::i18n::tr(
            "Make a bot at discord.com/developers, copy its token here, and invite it to a server of yours.",
        )
        .into_owned(),
        theme.secondary,
    ));
    host = host.push(
        row![
            field(theme, "remote-token", "Bot token", &ui.token, true, true)
                .on_input(|token| Message::Remote(Event::Token(token)))
                .on_submit(Message::Remote(Event::SaveToken))
                .width(Length::Fill),
            action(
                theme,
                "Save token",
                Kind::Primary,
                Some(Message::Remote(Event::SaveToken))
            ),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    );
    let mut folders = column![small(
        yapfast_iced_kit::i18n::tr("Folders it may work in:").into_owned(),
        theme.secondary
    )]
    .spacing(4);
    for (at, folder) in config.folders.iter().enumerate() {
        folders = folders.push(
            row![
                iced::widget::Text::raw(folder.clone())
                    .size(13)
                    .color(theme.text)
                    .width(Length::Fill),
                action(
                    theme,
                    "Remove",
                    Kind::Ghost,
                    Some(Message::Remote(Event::RemoveFolder(at)))
                ),
            ]
            .align_y(Alignment::Center),
        );
    }
    folders = folders.push(
        row![
            field(
                theme,
                "remote-folder",
                "C:\\Users\\you\\Projects",
                &ui.folder,
                false,
                true
            )
            .on_input(|folder| Message::Remote(Event::FolderField(folder)))
            .on_submit(Message::Remote(Event::AddFolder))
            .width(Length::Fill),
            action(
                theme,
                "Add folder",
                Kind::Ghost,
                Some(Message::Remote(Event::AddFolder))
            ),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    );
    host = host.push(folders);
    let status: String = match &state {
        Some(state) if state.state == "online" && state.paired => {
            yapfast_iced_kit::i18n::tr("Running and paired.").into_owned()
        }
        Some(state) if state.state == "online" => {
            yapfast_iced_kit::i18n::tr("Running.").into_owned()
        }
        Some(state) if state.state == "starting" => {
            yapfast_iced_kit::i18n::tr("Connecting…").into_owned()
        }
        Some(state) if state.state == "error" => state
            .error
            .clone()
            .unwrap_or_else(|| yapfast_iced_kit::i18n::tr("It stopped.").into_owned()),
        _ => yapfast_iced_kit::i18n::tr("Off.").into_owned(),
    };
    host = host.push(
        row![
            text(status)
                .size(13)
                .color(if running { theme.live } else { theme.muted })
                .width(Length::Fill),
            if running {
                action(
                    theme,
                    "Turn off",
                    Kind::Danger,
                    Some(Message::Remote(Event::StopAgent)),
                )
            } else {
                action(
                    theme,
                    "Turn on",
                    Kind::Primary,
                    Some(Message::Remote(Event::StartAgent)),
                )
            },
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    );
    // Who may control this computer: pairing only when asked for here, and
    // the paired device sent away at once.
    if let Some(state) = state.as_ref().filter(|state| state.state == "online") {
        let line: Element<'a, Message> = if state.paired {
            row![
                text("A device can control this computer.")
                    .size(13)
                    .color(theme.secondary)
                    .width(Length::Fill),
                action(
                    theme,
                    "Revoke access",
                    Kind::Danger,
                    Some(Message::Remote(Event::Revoke)),
                ),
            ]
            .spacing(8)
            .align_y(Alignment::Center)
            .into()
        } else if let Some(code) = &state.pairing {
            let until = state.pairing_until.unwrap_or(0);
            let muted = theme.muted;
            column![
                text("Type this code in the DiscFast that will control it:")
                    .size(13)
                    .color(theme.secondary),
                row![
                    iced::widget::Text::raw(code.clone())
                        .size(24)
                        .font(iced::Font::MONOSPACE)
                        .color(theme.text)
                        .width(Length::Fill),
                    action(
                        theme,
                        "Copy",
                        Kind::Ghost,
                        Some(Message::Remote(Event::CopyCode(code.clone()))),
                    ),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
                crate::widgets::live_text(Duration::from_secs(1), move || {
                    let left = until.saturating_sub(yapfast_core::clock::now_ms() / 1000);
                    yapfast_iced_kit::i18n::tr(&format!(
                        "It works for {}:{:02} more, once.",
                        left / 60,
                        left % 60
                    ))
                    .into_owned()
                })
                .ink(move || muted)
                .size(12),
            ]
            .spacing(6)
            .into()
        } else {
            row![
                text(if state.pairing_refused {
                    "Pairing closed after too many wrong codes."
                } else {
                    "No device can control this computer."
                })
                .size(13)
                .color(if state.pairing_refused {
                    theme.danger
                } else {
                    theme.secondary
                })
                .width(Length::Fill),
                action(
                    theme,
                    "Pair a device",
                    Kind::Primary,
                    Some(Message::Remote(Event::OpenPairing)),
                ),
            ]
            .spacing(8)
            .align_y(Alignment::Center)
            .into()
        };
        host = host.push(line);
    }
    if let Some(bot) = state.as_ref().and_then(|state| state.bot.clone()) {
        host = host.push(
            row![
                text("It must share a server with you to talk to you.")
                    .size(13)
                    .color(theme.secondary)
                    .width(Length::Fill),
                action(
                    theme,
                    "Invite the bot",
                    Kind::Ghost,
                    Some(Message::Link(agent::invite_link(&bot), iced::Point::ORIGIN)),
                ),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        );
    }
    if let Some((said, wrong)) = ui.note {
        host = host.push(if wrong {
            crate::form::error(theme, said)
        } else {
            text(said).size(13).color(theme.accent)
        });
    }
    column![control, crate::form::rule(theme), host]
        .spacing(14)
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_are_walked_as_the_computer_writes_them() {
        assert_eq!(child("F:\\", "Proyectos"), "F:\\Proyectos");
        assert_eq!(child("F:\\Proyectos", "web"), "F:\\Proyectos\\web");
        assert_eq!(child("/home/poxi", "web"), "/home/poxi/web");
        assert_eq!(
            parent("F:\\Proyectos\\web").as_deref(),
            Some("F:\\Proyectos")
        );
        assert_eq!(parent("F:\\Proyectos").as_deref(), Some("F:\\"));
        assert_eq!(parent("F:\\"), None);
        assert_eq!(parent("/home").as_deref(), Some("/"));
    }

    #[test]
    fn the_panel_is_named_as_chosen() {
        assert_eq!(name(Some("  Jarvis ")), "Jarvis");
        assert_eq!(name(Some("   ")), "Remote");
        assert_eq!(name(None), "Remote");
    }
}
