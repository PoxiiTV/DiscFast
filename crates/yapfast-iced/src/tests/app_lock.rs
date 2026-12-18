//! The PIN lock: the window shows only its screen at start and back from
//! the tray, until the PIN is typed; Settings → Window sets and removes it.

use iced::window;
use iced_test::simulator::Simulator;

use super::{local, preview, settings::open, shows};
use crate::{
    app::{App, Message},
    app_lock::Event,
    settings::Section,
};

fn lock(app: &mut App, event: Event) {
    let _ = app.update(Message::Lock(event));
}

fn locked_with(pin: &str) -> (App, tempfile::TempDir) {
    let (mut app, folder) = preview();
    app.layout.prefs.app_pin = Some(yapfast_core::app_lock::seal(pin));
    crate::app_lock::start(&mut app);
    (app, folder)
}

#[test]
fn without_a_pin_nothing_is_locked() {
    let (app, _folder) = preview();
    assert!(!app.lock.locked);
    assert!(!shows(&app, "Enter your PIN"));
}

#[test]
fn the_right_pin_unlocks_and_the_tray_locks_again() {
    let (mut app, _folder) = locked_with("2468");
    assert!(shows(&app, "Enter your PIN"));
    // Letters never get in, and a wrong PIN says so.
    lock(&mut app, Event::Type("12ab34".into()));
    lock(&mut app, Event::Unlock);
    assert!(app.lock.locked);
    assert!(shows(&app, "Wrong PIN."));
    lock(&mut app, Event::Type("2468".into()));
    lock(&mut app, Event::Unlock);
    assert!(!app.lock.locked);
    assert!(!shows(&app, "Enter your PIN"));
    // Closed to the tray, it asks again.
    app.shell.window = Some(window::Id::unique());
    let _ = app.close_window();
    assert!(app.lock.locked);
}

#[test]
fn five_wrong_pins_make_you_wait() {
    let (mut app, _folder) = locked_with("2468");
    for _ in 0..5 {
        lock(&mut app, Event::Type("1111".into()));
        lock(&mut app, Event::Unlock);
    }
    assert!(app.lock.waits(), "30 seconds");
    assert!(!shows(&app, "Enter your PIN"), "the countdown instead");
    // Even the right one waits, and Waited, which only refocuses, doesn't
    // end it early.
    lock(&mut app, Event::Waited);
    lock(&mut app, Event::Type("2468".into()));
    lock(&mut app, Event::Unlock);
    assert!(app.lock.locked);
}

#[test]
fn settings_set_change_and_remove_the_pin() {
    let (mut app, _folder) = preview();
    // The page whole in view, its PIN lock at the bottom.
    app.shell.frame = iced::Size::new(1280.0, 3000.0);
    crate::window_bar::fit_window(&mut app);
    open(&mut app, Section::DiscFastPlus);
    assert!(shows(&app, "Lock with a PIN"));
    lock(&mut app, Event::New("12".into()));
    lock(&mut app, Event::Repeat("12".into()));
    lock(&mut app, Event::Save);
    assert!(app.lock.sealed().is_none());
    assert!(shows(&app, "A PIN is 4 to 8 digits."));
    lock(&mut app, Event::New("1234".into()));
    lock(&mut app, Event::Repeat("1243".into()));
    lock(&mut app, Event::Save);
    assert!(shows(&app, "The PINs don't match."));
    lock(&mut app, Event::Repeat("1234".into()));
    lock(&mut app, Event::Save);
    let sealed = app.lock.sealed().expect("set");
    assert!(yapfast_core::app_lock::opens(&sealed, "1234"));
    assert!(!sealed.contains("1234$"), "never kept as typed");
    // Changing it asks for the current one.
    lock(&mut app, Event::New("5678".into()));
    lock(&mut app, Event::Repeat("5678".into()));
    lock(&mut app, Event::Save);
    assert!(shows(&app, "The current PIN is wrong."));
    lock(&mut app, Event::Current("1234".into()));
    lock(&mut app, Event::Save);
    let sealed = app.lock.sealed().expect("changed");
    assert!(yapfast_core::app_lock::opens(&sealed, "5678"));
    lock(&mut app, Event::Current("0000".into()));
    lock(&mut app, Event::Remove);
    assert!(app.lock.sealed().is_some());
    lock(&mut app, Event::Current("5678".into()));
    lock(&mut app, Event::Remove);
    assert!(app.lock.sealed().is_none());
}

#[test]
fn a_pin_in_layout_json_moves_beside_the_logins() {
    let (app, _folder) = locked_with("2468");
    assert!(app.layout.prefs.app_pin.is_none(), "gone from layout.json");
    assert!(app.lock.sealed().is_some());
    assert!(app.lock.locked);
}

#[test]
fn wrong_pins_and_their_wait_outlast_a_restart() {
    let (mut app, _folder) = locked_with("2468");
    for _ in 0..5 {
        lock(&mut app, Event::Type("1111".into()));
    }
    assert!(app.lock.waits());
    // The next start reads the same lock: still waiting.
    let (mut again, _other) = preview();
    crate::app_lock::start(&mut again);
    assert!(again.lock.locked);
    assert!(again.lock.waits());
    lock(&mut again, Event::Type("2468".into()));
    assert!(again.lock.locked, "the right PIN waits too");
}

#[test]
fn something_unread_brings_the_mark_everything_read_tile() {
    let tile = |app: &App| {
        crate::rail::rail(app, &Default::default())
            .iter()
            .any(|item| item.kind == crate::rail::Kind::ReadAll)
    };
    let (app, _folder) = preview();
    assert!(!tile(&app), "nothing unread, no tile");
    // A Discord server whose #general mentions her.
    let (mut app, _folder) = super::server::discord_server(0, |_, _| {});
    assert!(tile(&app));
    let _ = app.update(Message::Rail(crate::rail::Event::ReadAll));
    let marked: Vec<String> = std::mem::take(&mut app.client.sent)
        .into_iter()
        .filter_map(|command| match command {
            yapfast_core::chat::Command::MarkRead { room, .. } => Some(room),
            _ => None,
        })
        .collect();
    assert_eq!(marked, ["discord:10:11"], "its unread channel is read");
}

#[test]
fn the_last_digit_opens_without_enter() {
    let (mut app, _folder) = locked_with("135790");
    lock(&mut app, Event::Type("13579".into()));
    assert!(app.lock.locked, "one digit short");
    lock(&mut app, Event::Type("135790".into()));
    assert!(!app.lock.locked);
}

#[test]
fn a_pin_sealed_before_its_length_was_kept_still_opens() {
    let (mut app, _folder) = preview();
    let sealed = yapfast_core::app_lock::seal("2468");
    let old = sealed.rsplit_once('$').expect("length").0.to_owned();
    app.layout.prefs.app_pin = Some(old);
    crate::app_lock::start(&mut app);
    lock(&mut app, Event::Type("2468".into()));
    assert!(!app.lock.locked);
    // Sealed again, with its length.
    let again = app.lock.sealed().expect("kept");
    assert_eq!(yapfast_core::app_lock::digits(&again), Some(4));
}

/// The lock screen in Catppuccin Mocha, into `.local/capturas`:
/// `cargo test -p yapfast-iced capturas -- --ignored`.
#[test]
#[ignore = "writes pictures"]
fn capturas() {
    yapfast_iced_kit::i18n::install();
    let out = local().join("capturas");
    std::fs::create_dir_all(&out).expect("capturas");
    let save = |app: &App, name: &str| {
        let mut ui = Simulator::with_size(iced::Settings::default(), app.shell.frame, app.view());
        let snapshot = ui.snapshot(&iced::Theme::Dark).expect("drawn");
        let folder = tempfile::tempdir_in(local()).expect("a folder");
        snapshot
            .matches_image(folder.path().join("x.png"))
            .expect("written");
        let written = std::fs::read_dir(folder.path())
            .expect("folder")
            .flatten()
            .next()
            .expect("png");
        std::fs::copy(written.path(), out.join(name)).expect("copied");
    };
    let (mut app, _folder) = locked_with("2468");
    assert!(app.choose_theme("catppuccin-mocha"));
    app.shell.frame = iced::Size::new(1100.0, 700.0);
    crate::window_bar::fit_window(&mut app);
    lock(&mut app, Event::Type("246".into()));
    save(&app, "bloqueo.png");
    lock(&mut app, Event::Type("2461".into()));
    save(&app, "bloqueo-incorrecto.png");
    // The PIN outlasts the window: removed, the next one opens unlocked.
    lock(&mut app, Event::Current("2468".into()));
    lock(&mut app, Event::Remove);
    let (mut app, _other) = preview();
    assert!(app.choose_theme("catppuccin-mocha"));
    app.shell.frame = iced::Size::new(1280.0, 900.0);
    crate::window_bar::fit_window(&mut app);
    super::change(&mut app, |state| {
        if let Some(room) = state.rooms.iter_mut().find(|room| !room.direct) {
            std::sync::Arc::make_mut(room).unread = 3;
        }
    });
    save(&app, "rail.png");
    let item = app
        .client
        .state()
        .messages
        .iter()
        .find(|message| !message.own && !message.body.is_empty())
        .expect("someone's message")
        .item
        .clone();
    let translate = |app: &mut App, event| {
        let _ = app.update(Message::Translate(event));
    };
    translate(&mut app, crate::translate::Event::Toggle(item.clone()));
    translate(
        &mut app,
        crate::translate::Event::Translated(
            item,
            Ok(("¿Hay alguien por aquí esta noche?".into(), "en".into())),
        ),
    );
    save(&app, "traduccion.png");
    // The message logger: Riley's message edited, and one deleted after it.
    super::change(&mut app, |state| {
        let mut messages: Vec<_> = state.messages.iter().cloned().collect();
        let at = messages
            .iter()
            .position(|message| message.author == "Riley")
            .expect("Riley's");
        let riley = std::sync::Arc::make_mut(&mut messages[at]);
        state
            .edit_history
            .insert(riley.item.clone(), vec![riley.body.clone()]);
        riley.body = "Yep. I'll be free after dinner, around ten.".into();
        riley.edited = true;
        let mut gone = (*messages[at]).clone();
        gone.item = "gone".into();
        gone.id = "gone".into();
        gone.body = "Actually, never mind 🙃".into();
        gone.deleted = true;
        messages.insert(at + 1, std::sync::Arc::new(gone));
        state.messages = std::sync::Arc::new(messages);
    });
    save(&app, "registro.png");
    // The remote control's panel, behind the PIN of the lock above.
    super::extras::fill_remote(&mut app);
    app.layout.prefs.app_pin = Some(yapfast_core::app_lock::seal("2468"));
    crate::app_lock::start(&mut app);
    let _ = app.update(Message::Lock(Event::Type("2468".into())));
    let remote = |app: &mut App, event| {
        let _ = app.update(Message::Remote(event));
    };
    remote(&mut app, crate::remote_panel::Event::Open);
    save(&app, "remoto-pin.png");
    remote(&mut app, crate::remote_panel::Event::Pin("2468".into()));
    remote(&mut app, crate::remote_panel::Event::Unlock);
    remote(&mut app, crate::remote_panel::Event::Select("s1".into()));
    save(&app, "remoto.png");
    remote(
        &mut app,
        crate::remote_panel::Event::Confirm(crate::remote_panel::Confirm::Full),
    );
    save(&app, "remoto-confirmar.png");
    remote(&mut app, crate::remote_panel::Event::Unconfirm);
    remote(&mut app, crate::remote_panel::Event::Creating);
    remote(
        &mut app,
        crate::remote_panel::Event::Browse("F:\\Proyectos".into()),
    );
    save(&app, "remoto-nueva.png");
    remote(&mut app, crate::remote_panel::Event::Taking);
    save(&app, "remoto-retomar.png");
    remote(&mut app, crate::remote_panel::Event::Close);
    // The home side: pairing open for a while after asking for it.
    let opened = app.remote_ui.agent.take();
    app.remote_ui.agent = Some(yapfast_core::yapfast_discord::remote::agent::State {
        state: "online".into(),
        pairing: Some("482913".into()),
        pairing_until: Some(yapfast_core::yapfast_discord::remote::now_ms() / 1000 + 540),
        ..Default::default()
    });
    let _ = app.update(crate::app::settings(crate::settings::Event::Open(
        crate::settings::Section::DiscFastPlus,
    )));
    let frame = app.shell.frame;
    app.shell.frame = iced::Size::new(1280.0, 4200.0);
    crate::window_bar::fit_window(&mut app);
    save(&app, "remoto-emparejar.png");
    app.shell.frame = frame;
    crate::window_bar::fit_window(&mut app);
    app.remote_ui.agent = opened;
    let _ = app.update(crate::app::settings(crate::settings::Event::Close));
    // DiscFast+'s scam guard asking before a fake Nitro link.
    yapfast_core::yapfast_discord::scam::set_offline(true);
    let _ = app.update(Message::Link(
        "https://discord-nitro.gift/claim?code=free".into(),
        iced::Point::ORIGIN,
    ));
    save(&app, "estafa.png");
    let _ = app.update(Message::Dialog(crate::dialogs::Event::Leave(false)));
    yapfast_core::yapfast_discord::scam::set_offline(false);
    // DiscFast+'s scheduled messages: the dialog, one already waiting.
    app.client
        .dispatch(yapfast_core::application::Action::SetDraft(
            "¡Feliz cumpleaños, Ana! 🎂 Que lo pases genial".into(),
        ));
    let room = app.client.state().selected.clone().unwrap_or_default();
    app.client
        .app
        .state
        .scheduled
        .push(yapfast_core::application::Scheduled {
            id: "s1".into(),
            room,
            place: "#general".into(),
            body: "Recordad: partida a las 22:00 en el canal de voz".into(),
            at: yapfast_core::clock::now_ms() + 3 * 3600 * 1000,
            ..Default::default()
        });
    let _ = app.update(Message::Schedule(crate::schedule::Event::Open));
    save(&app, "programar.png");
    let _ = app.update(Message::Schedule(crate::schedule::Event::Close));
    app.client.app.state.scheduled.clear();
    // DiscFast+'s export, under way and then done.
    app.client.app.state.export = Some(yapfast_core::application::ExportJob {
        room: String::new(),
        title: "Amigos - #general".into(),
        messages: 12480,
        files: 312,
        result: None,
    });
    save(&app, "exportar.png");
    if let Some(job) = app.client.app.state.export.as_mut() {
        job.result = Some(Ok(
            "C:\\Users\\Poxi\\Documents\\DiscFast\\Amigos - #general 2026-12-18 19.30\\index.html"
                .into(),
        ));
    }
    save(&app, "exportado.png");
    app.client.app.state.export = None;
    // DiscFast+'s transcript under a voice message.
    app.layout.prefs.transcribe = Some(true);
    let mut voiced = String::new();
    super::change(&mut app, |state| {
        let mut messages: Vec<_> = state.messages.iter().cloned().collect();
        let last = messages.len() - 1;
        let message = std::sync::Arc::make_mut(&mut messages[last]);
        message.voice = Some(yapfast_core::chat::VoiceMessage {
            duration_ms: 7_200,
            waveform: std::sync::Arc::from(
                (0..64)
                    .map(|at| ((at * 37) % 200 + 40) as u8)
                    .collect::<Vec<u8>>(),
            ),
        });
        message.body = String::new();
        message.attachments = vec![yapfast_core::chat::Attachment {
            name: "voice-message.ogg".into(),
            size: None,
            image: false,
            dimensions: None,
            preview: None,
            preview_failed: false,
            placement: yapfast_core::chat::Placement::Message,
            from_embed: false,
            gif: None,
            spoiler: false,
            video: false,
            audio: false,
            url: Some("https://example.com/voice-message.ogg".into()),
            description: None,
        }];
        voiced = message.item.clone();
        state.messages = std::sync::Arc::new(messages);
    });
    app.client.app.state.transcripts.insert(
        voiced,
        yapfast_core::chat::Transcript::Done(
            "Hola, esto es una prueba del transcriptor de DiscFast. Esta noche jugamos a las 10 en el canal de voz.".into(),
        ),
    );
    save(&app, "transcripcion.png");
    app.layout.prefs.transcribe = None;
    app.client
        .dispatch(yapfast_core::application::Action::SetDraft(String::new()));
    // The mini player above the card: folded, the radio, then Spotify.
    super::change(&mut app, |state| {
        use yapfast_core::yapfast_discord::radio::Station;
        state.discord_linked = true;
        let station = |id: &str, name: &str, tags: &str| Station {
            id: id.into(),
            name: name.into(),
            tags: tags.into(),
            ..Station::default()
        };
        state.music.stations = vec![
            station("1", "Cadena 100", "pop, hits"),
            station("2", "LOS40 Classic", "80s, 90s, clásicos"),
            station("3", "Cadena SER", "noticias, deportes"),
            station("4", "Rock FM", "rock"),
            station("5", "Cadena Dial", "música en español"),
            station("6", "Radio Marca", "deportes"),
            station("7", "Kiss FM", "pop, baladas"),
        ];
        state.music.radio = yapfast_core::music::RadioNow {
            station: Some(state.music.stations[0].clone()),
            title: "Aitana - Los Ángeles".into(),
            ..Default::default()
        };
        state.music.spotify = Some(serde_json::json!({
            "playing": true,
            "track": "Despechá",
            "artists": ["ROSALÍA"],
            "duration_ms": 157_000,
            "position_ms": 61_000,
            "repeat": "context",
            "volume": 65,
            "device": "iPhone de Poxi",
        }));
    });
    app.layout.prefs.radio_stars = vec!["2".into()];
    app.layout.prefs.mini_player = Some(true);
    let player = |app: &mut App, event| {
        let _ = app.update(Message::Player(event));
    };
    save(&app, "reproductor.png");
    player(&mut app, crate::mini_player::Event::Fold);
    save(&app, "reproductor-radio.png");
    super::change(&mut app, |state| state.music.radio = Default::default());
    player(
        &mut app,
        crate::mini_player::Event::Tab(crate::mini_player::Tab::Spotify),
    );
    save(&app, "reproductor-spotify.png");
    player(&mut app, crate::mini_player::Event::Fold);
    open(&mut app, Section::DiscFastPlus);
    save(&app, "discfast-plus.png");
}
