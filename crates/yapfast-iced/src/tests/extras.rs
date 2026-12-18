//! DiscFast+'s extras in the window: friend alerts, and what an edited
//! message said before.

use std::sync::Arc;

use yapfast_core::chat::{Friend, Presence};

use super::{change, preview, shows};

// The friends are set without a sync, which would look itself.

fn friend(presence: Presence) -> Friend {
    Friend {
        id: "7".into(),
        name: "Ana".into(),
        nickname: None,
        avatar: None,
        decoration: None,
        presence: Some(presence),
        activity: None,
        activities: Default::default(),
        since: None,
        style: None,
    }
}

#[test]
fn a_friend_coming_online_alerts_only_with_alerts_on() {
    let (mut app, _folder) = preview();
    app.client.app.state.friends = vec![friend(Presence::Offline)];
    assert!(
        crate::friend_alerts::due(&mut app).is_empty(),
        "off by default"
    );
    app.layout.prefs.friend_alerts = Some(true);
    assert!(
        crate::friend_alerts::due(&mut app).is_empty(),
        "the first look says nothing"
    );
    app.client.app.state.friends = vec![friend(Presence::Online)];
    let alerts = crate::friend_alerts::due(&mut app);
    assert_eq!(alerts.len(), 1);
    assert_eq!(alerts[0].title, "Ana");
    assert_eq!(alerts[0].body, "Is online");
    assert!(crate::friend_alerts::due(&mut app).is_empty(), "once");
}

#[test]
fn an_edited_message_shows_what_it_said_before() {
    let (mut app, _folder) = preview();
    let item = app
        .client
        .state()
        .messages
        .iter()
        .find(|message| !message.body.is_empty())
        .expect("a message")
        .item
        .clone();
    change(&mut app, |state| {
        state.edit_history.insert(item, vec!["lo que decía".into()]);
        state.messages = Arc::new(state.messages.iter().cloned().collect());
    });
    app.remeasure();
    assert!(shows(&app, "Before it was edited:"));
}

/// A paired panel's sessions and a conversation, as an agent would have
/// sent them.
pub(super) fn fill_remote(app: &mut crate::app::App) {
    use yapfast_core::yapfast_discord::remote::{Entry, Mode, Session, Status};
    let session = |id: &str, name: &str, status| Session {
        id: id.into(),
        name: name.into(),
        folder: format!("F:\\Proyectos\\{name}"),
        mode: Mode::Edit,
        claude: Some(format!("{id}-claude")),
        status,
        ..Session::default()
    };
    change(app, |state| {
        let remote = &mut state.remote;
        remote.paired = true;
        remote.computer = "PC de casa".into();
        remote.heard = Some(yapfast_core::yapfast_discord::remote::now_ms());
        remote.folders = vec!["F:\\Proyectos".into()];
        remote.browsed = Some((
            "F:\\Proyectos".into(),
            ["cdtaller", "DiscFast", "PoxiTerminal", "web-poxi"]
                .map(String::from)
                .to_vec(),
        ));
        remote.recent = vec![
            yapfast_core::yapfast_discord::remote::Recent {
                claude: "74de381b".into(),
                folder: "F:\\Proyectos\\DiscFast".into(),
                first: "Añade la radio y Spotify al reproductor".into(),
                updated: 0,
            },
            yapfast_core::yapfast_discord::remote::Recent {
                claude: "99be648d".into(),
                folder: "F:\\Proyectos\\web-poxi".into(),
                first: "Revisa por qué tarda en cargar la portada".into(),
                updated: 0,
            },
        ];
        let mut working = session("s1", "DiscFast", Status::Blocked);
        working.live = true;
        working.context = 64_000;
        working.doing = Some("Bash · cargo test auth".into());
        working.asks = vec![yapfast_core::yapfast_discord::remote::Ask {
            id: "a1".into(),
            tool: "Bash".into(),
            detail: "cargo test auth".into(),
            body: "cargo test auth -- --nocapture".into(),
        }];
        working.todos = [
            ("Leer cómo se valida la sesión", "completed"),
            ("Renovar el token caducado", "completed"),
            ("Pasar las pruebas de auth", "in_progress"),
        ]
        .map(
            |(text, state)| yapfast_core::yapfast_discord::remote::Todo {
                text: text.into(),
                state: state.into(),
            },
        )
        .to_vec();
        let mut away = session("s3", "web-poxi", Status::Idle);
        away.at_home = true;
        remote.sessions = vec![
            working,
            session("s2", "PoxiTerminal", Status::Working),
            away,
        ];
        remote.histories.insert(
            "s1".into(),
            vec![
                Entry::You {
                    text: "Arregla el bug del login y pasa las pruebas".into(),
                },
                Entry::Text {
                    text: "Voy a mirar cómo se valida la sesión al iniciar.".into(),
                },
                Entry::Tool {
                    id: "t1".into(),
                    name: "Read".into(),
                    detail: "src/auth/login.rs".into(),
                    body: String::new(),
                },
                Entry::Tool {
                    id: "t2".into(),
                    name: "Edit".into(),
                    detail: "src/auth/login.rs".into(),
                    body: "src/auth/login.rs\n- if token.expired() { return Err(Expired) }\n+ if token.expired() { token = refresh(token)?; }".into(),
                },
                Entry::Output {
                    id: "t2".into(),
                    text: "The file src/auth/login.rs has been updated.".into(),
                    failed: false,
                },
                Entry::Text {
                    text: "El token caducado no se renovaba: ya lo he corregido.".into(),
                },
                Entry::Tool {
                    id: "t3".into(),
                    name: "Bash".into(),
                    detail: "cargo test auth".into(),
                    body: "cargo test auth".into(),
                },
            ],
        );
    });
}

#[test]
fn the_remote_panel_asks_for_the_pin_then_shows_the_sessions() {
    use crate::{app::Message, remote_panel::Event};
    let (mut app, _folder) = preview();
    let remote = |app: &mut crate::app::App, event| {
        let _ = app.update(Message::Remote(event));
    };
    remote(&mut app, Event::Open);
    assert!(shows(
        &app,
        "Set a PIN in Settings → DiscFast+ → PIN lock first: it guards this panel."
    ));
    remote(&mut app, Event::Close);
    // A PIN set, and the lock screen passed.
    app.layout.prefs.app_pin = Some(yapfast_core::app_lock::seal("2468"));
    crate::app_lock::start(&mut app);
    let _ = app.update(Message::Lock(crate::app_lock::Event::Type("2468".into())));
    fill_remote(&mut app);
    remote(&mut app, Event::Open);
    assert!(shows(&app, "Enter your PIN"));
    remote(&mut app, Event::Pin("1111".into()));
    remote(&mut app, Event::Unlock);
    assert!(shows(&app, "Wrong PIN."));
    remote(&mut app, Event::Pin("2468".into()));
    remote(&mut app, Event::Unlock);
    assert!(shows(&app, "PoxiTerminal"));
    remote(&mut app, Event::Select("s1".into()));
    assert!(
        shows(&app, "Interrupt"),
        "a working session can be interrupted"
    );
    assert!(shows(&app, "Always in this session"), "what it asks shows");
    assert!(
        shows(&app, "Pasar las pruebas de auth"),
        "its task list shows"
    );
    remote(&mut app, Event::Select("s3".into()));
    assert!(shows(
        &app,
        "It's in use in a terminal on your computer. What you send here goes on from there."
    ));
}

#[test]
fn the_remote_panel_tells_when_a_session_finishes_or_asks() {
    use yapfast_core::yapfast_discord::remote::{Ask, Status};
    let (mut app, _folder) = preview();
    fill_remote(&mut app);
    assert!(
        crate::remote_panel::due(&mut app).is_empty(),
        "nothing at the first look"
    );
    // Changed as the backend would, not yet looked at.
    {
        let sessions = &mut app.client.app.state.remote.sessions;
        sessions[1].status = Status::Idle;
        sessions[2].asks.push(Ask {
            id: "a2".into(),
            tool: "Write".into(),
            ..Ask::default()
        });
    }
    let alerts = crate::remote_panel::due(&mut app);
    let said: Vec<&str> = alerts.iter().map(|alert| alert.body.as_str()).collect();
    assert_eq!(said, ["It finished.", "It wants to use Write"]);
    assert!(crate::remote_panel::due(&mut app).is_empty(), "told once");
}

#[test]
fn the_remote_panels_pin_waits_after_wrong_ones_as_the_lock_does() {
    use crate::{app::Message, remote_panel::Event};
    let (mut app, _folder) = preview();
    app.layout.prefs.app_pin = Some(yapfast_core::app_lock::seal("2468"));
    crate::app_lock::start(&mut app);
    let _ = app.update(Message::Lock(crate::app_lock::Event::Type("2468".into())));
    fill_remote(&mut app);
    let remote = |app: &mut crate::app::App, event| {
        let _ = app.update(Message::Remote(event));
    };
    remote(&mut app, Event::Open);
    for _ in 0..5 {
        remote(&mut app, Event::Pin("1111".into()));
        remote(&mut app, Event::Unlock);
    }
    assert!(app.lock.waits(), "five wrong PINs make it wait");
    remote(&mut app, Event::Pin("2468".into()));
    remote(&mut app, Event::Unlock);
    assert!(
        !shows(&app, "PoxiTerminal"),
        "not even the right PIN opens it while it waits"
    );
}

#[test]
fn allowing_always_or_everything_is_confirmed_first() {
    use crate::{
        app::Message,
        remote_panel::{Confirm, Event},
    };
    let (mut app, _folder) = preview();
    app.layout.prefs.app_pin = Some(yapfast_core::app_lock::seal("2468"));
    crate::app_lock::start(&mut app);
    let _ = app.update(Message::Lock(crate::app_lock::Event::Type("2468".into())));
    fill_remote(&mut app);
    let remote = |app: &mut crate::app::App, event| {
        let _ = app.update(Message::Remote(event));
    };
    remote(&mut app, Event::Open);
    remote(&mut app, Event::Pin("2468".into()));
    remote(&mut app, Event::Unlock);
    remote(&mut app, Event::Select("s1".into()));
    remote(&mut app, Event::Confirm(Confirm::Full));
    assert!(shows(&app, "Yes, everything"));
    remote(&mut app, Event::Unconfirm);
    assert!(!shows(&app, "Yes, everything"));
    remote(&mut app, Event::Confirm(Confirm::Always("a1".into())));
    assert!(shows(&app, "Yes, always"));
    remote(&mut app, Event::Confirmed);
    assert!(!shows(&app, "Yes, always"), "done once confirmed");
}

#[test]
fn a_scam_link_asks_first_in_red_with_the_guard_on() {
    use crate::app::Message;
    use yapfast_core::yapfast_discord::scam;
    let (mut app, _folder) = preview();
    let follow = |app: &mut crate::app::App, link: &str| {
        let _ = app.update(Message::Link(link.into(), iced::Point::ORIGIN));
    };
    scam::set_offline(true);
    follow(&mut app, "https://discord-nitro.gift/claim");
    assert_eq!(
        app.leaving.as_deref(),
        Some("https://discord-nitro.gift/claim")
    );
    assert!(shows(&app, "This link looks like a scam"));
    assert!(shows(&app, "Open anyway"));
    let _ = app.update(Message::Dialog(crate::dialogs::Event::Leave(false)));
    assert_eq!(app.leaving, None);
    // A plain link opens at once, as it does without the guard.
    follow(&mut app, "https://example.com/page");
    assert_eq!(app.leaving, None);
    scam::set_offline(false);
    follow(&mut app, "https://discord-nitro.gift/claim");
    assert_eq!(app.leaving, None, "the guard off, it opens");
}
