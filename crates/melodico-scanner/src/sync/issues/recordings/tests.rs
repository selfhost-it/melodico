use super::{RecordingDecision, State, choose, pairs, rows};
use serde_json::{Value, json};

fn pending() -> State {
    let mut s: State = serde_json::from_value(json!({
        "ids":[7], "bindings":[null], "track_albums":["Album"], "track_releases":[null],
        "issue":"ambiguous"
    }))
    .unwrap();
    s.file = json!({
        "album":{"title":{"value":"Album"}},
        "tracks":[{
            "path":"one.flac",
            "fingerprint":"1:aa",
            "title":{"value":"Song"},
            "artists":{"value":["Band"]},
            "number":{"value":4},
            "durationMs":99123,
        }]
    });
    s.tags = s.file.clone();
    s.tags["tracks"][0]["fingerprint"] = json!("2:bb");
    s.tags["tracks"][0]["number"] = Value::Null;
    s
}

fn row(s: &State) -> Value {
    serde_json::to_value(&rows(s, &pairs(s))[0]).unwrap()
}

#[test]
fn grouping_requires_unique_complete_evidence_and_no_contradictions() {
    let mut s = pending();
    assert_eq!(row(&s)["group"], "position");
    s.tags["tracks"][0]["number"] = json!({"value":3});
    assert!(row(&s)["group"].is_null());
    s.tags["tracks"][0]["number"] = json!({"value":4});
    s.tags["tracks"][0]["artists"]["value"][0] = json!("Band, Friend");
    assert_eq!(row(&s)["group"], "guests");
    s.file["tracks"][0]["guests"]["value"] = json!(["Friend"]);
    assert_eq!(row(&s)["saved"]["artist"], "Band · Friend");
    assert_eq!(row(&s)["group"], "guests");
    s.file["tracks"][0]["guests"]["value"] = json!(["Other"]);
    assert!(row(&s)["group"].is_null());
    s.file["tracks"][0]["guests"] = Value::Null;
    s.tags["tracks"][0]["artists"]["value"][0] = json!("Other Band, Friend");
    assert!(row(&s)["group"].is_null());
    s.tags["tracks"][0]["artists"]["value"][0] = json!("Band, Friend");
    s.tags["tracks"][0]["durationMs"] = json!(99124);
    assert!(row(&s)["group"].is_null());
    s.tags["tracks"][0]["durationMs"] = json!(99123);
    s.track_albums[0] = None;
    assert!(row(&s)["group"].is_null());
    s.track_albums[0] = Some("Album".into());
    let mut duplicate = s.file["tracks"][0].clone();
    duplicate["path"] = json!("two.flac");
    s.file["tracks"].as_array_mut().unwrap().push(duplicate);
    assert!(row(&s)["group"].is_null());
    assert_eq!(row(&s)["reasons"], json!(["artist", "multiple"]));
    s.file["tracks"][1]["path"] = json!("one.flac");
    assert_eq!(pairs(&s), Vec::new());
}

#[test]
fn contradictory_recording_ids_block_a_forged_confirmation() {
    let mut s = pending();
    s.file["tracks"][0]["musicBrainzRecording"] = json!({"value":"A"});
    s.tags["tracks"][0]["musicBrainzRecording"] = json!({"value":"B"});
    let comparison = row(&s);
    assert_eq!(comparison["can_confirm"], false);
    assert!(comparison["group"].is_null());
    assert_eq!(comparison["reasons"], json!(["number", "recording_id"]));
    assert!(!choose(
        &mut s,
        &[RecordingDecision {
            track_id: 7,
            same: true
        }]
    ));
}
