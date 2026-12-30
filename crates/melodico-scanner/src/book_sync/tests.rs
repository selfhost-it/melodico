use super::*;

fn year(y: u32) -> Value {
    json!({"value":y,"source":"tags"})
}

fn tagged(y: u32) -> Value {
    document(json!({"year":year(y)}), Value::Null)
}

fn valid(value: &Value) -> Document {
    Document::Valid {
        value: value.clone(),
        hash: crate::covers::hash(value.to_string().as_bytes()),
    }
}

#[test]
fn local_decisions_survive_unrelated_edits_and_repeated_observations() {
    let mut state = State::default();
    let mut doc = tagged(1976);
    reconcile(&mut state, valid(&doc), tagged(1985), false, "first");
    let corrected = json!({"value":1977,"source":"manual"});
    state.visible["audiobook"]["year"] = corrected.clone();
    state.local.insert("year".into(), corrected);
    doc["audiobook"]["genres"] = json!({"source":"manual","value":["Stories"]});
    reconcile(&mut state, valid(&doc), tagged(1985), false, "later");
    assert!(state.conflicts.is_empty());
    assert_eq!(state.visible["audiobook"]["year"]["value"], 1977);
    doc["audiobook"]["year"] = year(1978);
    for _ in 0..2 {
        reconcile(&mut state, valid(&doc), tagged(1985), false, "later");
        assert_eq!(state.conflicts.len(), 1);
        assert_eq!(state.conflicts["year"]["value"], 1978);
        assert_eq!(state.visible["audiobook"]["year"]["value"], 1977);
        assert_eq!(state.visible["audiobook"]["genres"]["value"][0], "Stories");
        assert!(!state.pending);
    }
}

#[test]
fn tag_changes_repair_an_existing_document_but_preserve_manual_values() {
    let mut state = State::default();
    let doc = tagged(1976);
    reconcile(&mut state, valid(&doc), tagged(1977), true, "first");
    assert_eq!(state.visible["audiobook"]["year"]["value"], 1976);
    assert!(!state.pending);
    reconcile(&mut state, valid(&doc), tagged(1978), true, "later");
    assert!(state.pending);
    assert_eq!(state.visible["audiobook"]["year"]["value"], 1978);
    let doc = tagged(1979);
    reconcile(&mut state, valid(&doc), tagged(1980), true, "again");
    assert_eq!(state.conflicts["year"]["source"], "manual");
    assert_eq!(state.visible["audiobook"]["year"]["value"], 1978);
    assert!(state.blocked());
}

#[test]
fn restoring_a_tag_after_undo_keeps_following_the_recording() {
    let mut state = State::default();
    reconcile(&mut state, Document::Missing, tagged(1990), false, "first");
    state.local.insert("year".into(), year(1990));
    for _ in 0..2 {
        reconcile(&mut state, Document::Missing, tagged(2001), false, "later");
        assert_eq!(state.visible["audiobook"]["year"], year(2001));
        assert!(state.conflicts.is_empty());
    }
}
