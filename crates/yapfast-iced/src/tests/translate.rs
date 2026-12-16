//! DiscFast+'s translator, with the service's answers made up: a message
//! translated under itself until Show original, the draft translated in
//! place, and the DeepL key kept and removed.

use super::{preview, shows};
use crate::{
    app::{App, Message},
    translate::Event,
};

fn translate(app: &mut App, event: Event) {
    let _ = app.update(Message::Translate(event));
}

/// Someone else's message in the open room.
fn theirs(app: &App) -> String {
    app.client
        .state()
        .messages
        .iter()
        .find(|message| !message.own && !message.body.is_empty())
        .expect("someone's message")
        .item
        .clone()
}

#[test]
fn a_message_translates_under_itself_until_show_original() {
    let (mut app, _folder) = preview();
    let item = theirs(&app);
    translate(&mut app, Event::Toggle(item.clone()));
    assert!(shows(&app, "Translating…"));
    translate(
        &mut app,
        Event::Translated(
            item.clone(),
            Ok(("¿Alguien por aquí esta noche?".into(), "en".into())),
        ),
    );
    assert!(shows(&app, "¿Alguien por aquí esta noche?"));
    assert!(shows(&app, "Translated from english"));
    translate(&mut app, Event::Toggle(item.clone()));
    assert!(
        !shows(&app, "¿Alguien por aquí esta noche?"),
        "the original again"
    );
    // An answer after Show original shows nothing.
    translate(
        &mut app,
        Event::Translated(item, Ok(("tarde".into(), "en".into()))),
    );
    assert!(!shows(&app, "tarde"));
}

#[test]
fn a_failed_translation_says_why() {
    let (mut app, _folder) = preview();
    let item = theirs(&app);
    translate(&mut app, Event::Toggle(item.clone()));
    translate(
        &mut app,
        Event::Translated(item, Err("Too long to translate.".into())),
    );
    assert!(shows(&app, "Too long to translate."));
}

#[test]
fn turned_off_nothing_translates() {
    let (mut app, _folder) = preview();
    app.layout.prefs.translator = Some(false);
    let item = theirs(&app);
    translate(&mut app, Event::Toggle(item));
    assert!(app.client.state().translations.is_empty());
}

#[test]
fn the_draft_is_replaced_by_its_translation() {
    let (mut app, _folder) = preview();
    let room = app.client.state().selected.clone().expect("a room");
    translate(
        &mut app,
        Event::DraftTranslated(room, Ok(("see you tonight".into(), "es".into()))),
    );
    assert_eq!(app.composer.draft.text(), "see you tonight");
    assert_eq!(app.client.state().draft(), "see you tonight");
}

#[test]
fn the_deepl_key_is_kept_and_removed() {
    let (mut app, _folder) = preview();
    assert!(!app.translator.has_key);
    translate(&mut app, Event::SaveKey);
    assert!(!app.translator.has_key, "nothing pasted");
    translate(&mut app, Event::KeyField(" 1234-abcd:fx ".into()));
    translate(&mut app, Event::SaveKey);
    assert!(app.translator.has_key);
    translate(&mut app, Event::RemoveKey);
    assert!(!app.translator.has_key);
}
