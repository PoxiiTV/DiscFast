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
