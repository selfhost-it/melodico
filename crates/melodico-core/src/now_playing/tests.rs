use super::*;

fn entry(user_id: i64, track_id: i64, state: State, position_ms: i64) -> Entry {
    Entry {
        user_id,
        track_id,
        state,
        position_ms,
        client: "melodico web".to_owned(),
        updated_at: 0,
    }
}

/// The register, and the data of each `nowplaying.changed` it sent, with the audience.
fn register() -> (
    NowPlaying,
    tokio::sync::broadcast::Receiver<crate::events::Event>,
) {
    let events = Events::default();
    let receiver = events.subscribe();
    (NowPlaying::new(events), receiver)
}

/// The entries of the events sent so far, as (user, track) per event.
fn sent(
    receiver: &mut tokio::sync::broadcast::Receiver<crate::events::Event>,
) -> Vec<Vec<(i64, i64)>> {
    let mut all = Vec::new();
    while let Ok(event) = receiver.try_recv() {
        assert_eq!(
            (event.name, event.audience),
            ("nowplaying.changed", Audience::Admins)
        );
        let data: serde_json::Value = serde_json::from_str(&event.data).unwrap();
        let entries = data["entries"].as_array().unwrap();
        let pairs = entries.iter().map(|e| {
            (
                e["user_id"].as_i64().unwrap(),
                e["track_id"].as_i64().unwrap(),
            )
        });
        all.push(pairs.collect());
    }
    all
}

#[test]
fn an_entry_ends_90_seconds_after_its_last_update() {
    let (register, mut receiver) = register();
    let start = Instant::now();
    register.set("session:a", Some(entry(1, 7, State::Playing, 0)), start);
    let update = start + Duration::from_secs(60);
    register.set(
        "session:a",
        Some(entry(1, 7, State::Playing, 60_000)),
        update,
    );
    let before = update + TTL.saturating_sub(Duration::from_secs(1));
    register.sweep(before);
    assert_eq!(register.list(before), [entry(1, 7, State::Playing, 60_000)]);
    let after = update + TTL;
    assert_eq!(register.list(after), Vec::<Entry>::new());
    register.sweep(after);
    // Started, then ended: the update of the position alone sent nothing.
    assert_eq!(sent(&mut receiver), [vec![(1, 7)], vec![]]);
}

#[test]
fn an_entry_set_for_longer_ends_after_its_life_and_never_before_90_seconds() {
    let (register, mut receiver) = register();
    let start = Instant::now();
    let song = Duration::from_secs(240);
    register.set_for("app:3", Some(entry(1, 7, State::Playing, 0)), start, song);
    register.set_for(
        "app:4",
        Some(entry(2, 8, State::Playing, 0)),
        start,
        Duration::ZERO,
    );
    let middle = start + TTL;
    register.sweep(middle);
    assert_eq!(register.list(middle), [entry(1, 7, State::Playing, 0)]);
    let end = start + song;
    register.sweep(start + Duration::from_secs(239));
    assert_eq!(register.list(end), Vec::<Entry>::new());
    register.sweep(end);
    assert_eq!(
        sent(&mut receiver),
        [vec![(1, 7)], vec![(1, 7), (2, 8)], vec![(1, 7)], vec![]]
    );
}

#[test]
fn the_admins_hear_of_each_change_of_track_or_state() {
    let (register, mut receiver) = register();
    let now = Instant::now();
    register.set("session:a", Some(entry(1, 7, State::Playing, 0)), now);
    register.set("key:3", Some(entry(2, 8, State::Playing, 0)), now);
    register.set("session:a", Some(entry(1, 7, State::Paused, 5_000)), now);
    register.set("session:a", Some(entry(1, 9, State::Playing, 0)), now);
    register.set("key:3", None, now);
    register.set("key:3", None, now);
    assert_eq!(
        sent(&mut receiver),
        [
            vec![(1, 7)],
            vec![(1, 7), (2, 8)],
            vec![(1, 7), (2, 8)],
            vec![(1, 9), (2, 8)],
            vec![(1, 9)],
        ]
    );
    assert_eq!(register.list(now), [entry(1, 9, State::Playing, 0)]);
}

#[test]
fn an_update_sweeps_the_entries_that_ended() {
    let (register, mut receiver) = register();
    let start = Instant::now();
    register.set("session:a", Some(entry(1, 7, State::Playing, 0)), start);
    let later = start + TTL;
    register.set("session:b", Some(entry(2, 8, State::Paused, 0)), later);
    assert_eq!(sent(&mut receiver), [vec![(1, 7)], vec![(2, 8)]]);
    assert_eq!(register.list(later), [entry(2, 8, State::Paused, 0)]);
}

#[test]
fn the_entries_of_a_deleted_user_go_at_once() {
    let (register, mut receiver) = register();
    let now = Instant::now();
    register.set("session:a", Some(entry(1, 7, State::Playing, 0)), now);
    let song = Duration::from_secs(240);
    register.set_for("app:3", Some(entry(1, 8, State::Paused, 0)), now, song);
    register.set("session:b", Some(entry(2, 9, State::Playing, 0)), now);
    register.remove_user(1);
    // Nothing more to remove: no event.
    register.remove_user(1);
    assert_eq!(register.list(now), [entry(2, 9, State::Playing, 0)]);
    let sent = sent(&mut receiver);
    assert_eq!((sent.len(), sent.last()), (4, Some(&vec![(2, 9)])));
}
