use serde_json::json;

use super::{Audience, Events};

#[test]
fn audiences_admit_their_users() {
    assert!(Audience::All.admits(2, false));
    assert!(Audience::Admins.admits(1, true));
    assert!(!Audience::Admins.admits(2, false));
    assert!(Audience::User(2).admits(2, false));
    assert!(!Audience::User(2).admits(3, false));
    assert!(!Audience::User(2).admits(1, true));
}

#[test]
fn subscribers_receive_the_events_published_after_they_subscribe() {
    let events = Events::default();
    // Nobody listens yet: the event is dropped.
    events.publish("library.changed", Audience::All, &json!({}));
    let mut received = events.subscribe();
    events.publish(
        "settings.changed",
        Audience::Admins,
        &json!({ "key": "schedule.scan" }),
    );
    let event = received.try_recv().expect("an event");
    assert_eq!(event.name, "settings.changed");
    assert_eq!(&*event.data, r#"{"key":"schedule.scan"}"#);
    assert_eq!(event.audience, Audience::Admins);
    assert!(received.try_recv().is_err());
}
