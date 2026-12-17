//! DiscFast+ in the core. A Discord message too long for Discord goes as several, one
//! at a time, each once Discord took the one before.

use super::*;

fn channel() -> Application {
    use yapfast_discord::ready::{Channel, Server};
    let mut app = connected();
    app.apply(discord_event(yapfast_discord::service::Snapshot {
        status: yapfast_discord::service::Status::Online,
        user_id: Some("1".into()),
        servers: vec![MarkedServer::from(Server {
            id: "10".into(),
            name: "Test".into(),
            text_channels: vec![Channel {
                id: "21".into(),
                name: "general".into(),
                ..Default::default()
            }],
            ..Default::default()
        })],
        ..Default::default()
    }));
    app.dispatch(Action::Navigate(Navigation::Server("discord:10".into())));
    app.dispatch(Action::SelectRoom("discord:10:21".into()));
    app.apply(Event::Timeline {
        room: "discord:10:21".into(),
        messages: timeline(vec![]),
    });
    app.dispatch(Action::SplitLong(true));
    app
}

/// The body of the message `effects` send, if they send one.
fn sent(effects: Vec<Effect>) -> Option<String> {
    effects.into_iter().find_map(|effect| match effect {
        Effect::Backend(Command::Send { body, .. }) => Some(body),
        _ => None,
    })
}

fn took(app: &mut Application, body: &str) -> Vec<Effect> {
    app.apply(Event::SendResult {
        room: "discord:10:21".into(),
        body: body.into(),
        result: Ok(()),
    })
}

#[test]
fn a_long_message_goes_in_parts_one_after_another() {
    let mut app = channel();
    let paragraph = "palabra ".repeat(200);
    let text = format!(
        "{}\n\n{}\n\n{}",
        paragraph.trim(),
        paragraph.trim(),
        paragraph.trim()
    );
    app.dispatch(Action::SetDraft(text));
    let first = sent(app.dispatch(Action::Send)).expect("the first part");
    assert!(first.encode_utf16().count() <= 2_000);
    let second = sent(took(&mut app, &first)).expect("the second, once the first went");
    let third = sent(took(&mut app, &second)).expect("the third");
    assert!(sent(took(&mut app, &third)).is_none(), "nothing more");
    assert_eq!(app.state.draft(), "", "the composer emptied");
    assert_eq!(
        format!("{first}\n\n{second}\n\n{third}")
            .split_whitespace()
            .count(),
        600,
        "every word went"
    );
}

#[test]
fn a_part_that_fails_leaves_the_whole_text() {
    let mut app = channel();
    let text = "palabra ".repeat(500);
    app.dispatch(Action::SetDraft(text.clone()));
    let first = sent(app.dispatch(Action::Send)).expect("the first part");
    app.apply(Event::SendResult {
        room: "discord:10:21".into(),
        body: first,
        result: Err("offline"),
    });
    assert_eq!(app.state.draft(), text);
}

#[test]
fn too_long_even_split_isnt_sent() {
    let mut app = channel();
    app.dispatch(Action::SetDraft("palabra ".repeat(2_000)));
    assert!(sent(app.dispatch(Action::Send)).is_none());
    assert!(
        app.state
            .notice
            .as_deref()
            .is_some_and(|notice| notice.starts_with("Too long"))
    );
}

#[test]
fn turned_off_it_goes_whole() {
    let mut app = channel();
    app.dispatch(Action::SplitLong(false));
    let text = "palabra ".repeat(500);
    app.dispatch(Action::SetDraft(text.clone()));
    assert_eq!(sent(app.dispatch(Action::Send)), Some(text));
}

/// The permissions viewer lists what a member may do in a server's channel,
/// and nothing outside a server.
#[test]
fn a_members_permissions_are_listed_in_a_server() {
    let app = channel();
    let me = "1";
    let held = app
        .member_permissions("discord:10:21", me)
        .expect("a server's channel");
    assert_eq!(held.len(), 30);
    assert!(held.iter().any(|(name, _)| *name == "Send messages"));
    assert!(app.member_permissions("dm", me).is_none());
}

fn said(item: &str, body: &str, edited: bool) -> ChatMessage {
    ChatMessage {
        id: item.into(),
        item: item.into(),
        body: body.into(),
        edited,
        ..Default::default()
    }
}

fn arrive(app: &mut Application, messages: Vec<ChatMessage>) {
    app.apply(Event::Timeline {
        room: "discord:10:21".into(),
        messages: timeline(messages),
    });
}

/// The message logger: an edited message keeps what it said before; off,
/// it keeps nothing.
#[test]
fn edits_keep_what_they_said() {
    let mut app = channel();
    app.dispatch(Action::KeepDeleted(true));
    arrive(&mut app, vec![said("e:1", "hola", false)]);
    arrive(&mut app, vec![said("e:1", "hola, ¿qué tal?", true)]);
    arrive(&mut app, vec![said("e:1", "hola, ¿qué tal?", true)]);
    assert_eq!(app.state.edit_history["e:1"], vec!["hola".to_owned()]);
    app.dispatch(Action::KeepDeleted(false));
    assert!(app.state.edit_history.is_empty());
    arrive(&mut app, vec![said("e:1", "hola otra vez", true)]);
    assert!(app.state.edit_history.is_empty());
}

/// The message logger: a message the backend drops stays, flagged deleted;
/// off, it goes.
#[cfg(feature = "plugins")]
#[test]
fn deleted_messages_stay() {
    let mut app = channel();
    app.dispatch(Action::KeepDeleted(true));
    arrive(
        &mut app,
        vec![said("e:1", "hola", false), said("e:2", "adiós", false)],
    );
    arrive(&mut app, vec![said("e:1", "hola", false)]);
    let gone = app
        .state
        .messages
        .iter()
        .find(|message| message.item == "e:2")
        .expect("kept");
    assert!(gone.deleted && gone.body == "adiós");
    app.dispatch(Action::KeepDeleted(false));
    arrive(&mut app, vec![said("e:1", "hola", false)]);
    assert!(
        app.state
            .messages
            .iter()
            .all(|message| message.item != "e:2")
    );
}
