use super::*;

fn order(desc: bool) -> Order {
    Order::new("title", "al.sort_title", KeyType::Text, desc, None)
}

#[test]
fn a_cursor_reads_back_in_its_order() {
    let mark = Mark {
        sort: "title".into(),
        desc: false,
        key: Key::Text("abba".into()),
        id: 7,
    };
    let cursor = URL_SAFE_NO_PAD.encode(serde_json::to_vec(&mark).unwrap());
    let after = order(false).after(&cursor).unwrap();
    assert_eq!(
        after,
        After {
            key: Key::Text("abba".into()),
            id: 7
        }
    );
}

#[test]
fn a_cursor_of_another_sort_direction_or_type_is_refused() {
    let encode = |sort: &str, desc: bool, key: Key| {
        let mark = Mark {
            sort: sort.into(),
            desc,
            key,
            id: 1,
        };
        URL_SAFE_NO_PAD.encode(serde_json::to_vec(&mark).unwrap())
    };
    for cursor in [
        encode("year", false, Key::Text("a".into())),
        encode("title", true, Key::Text("a".into())),
        encode("title", false, Key::Int(3)),
        "not a cursor".to_owned(),
        URL_SAFE_NO_PAD.encode(b"{}"),
    ] {
        assert!(
            matches!(order(false).after(&cursor), Err(Error::Invalid(_))),
            "{cursor}"
        );
    }
}

#[test]
fn a_real_key_keeps_its_type() {
    let real = Order::new("rating", "x", KeyType::Real, true, None);
    let mark = Mark {
        sort: "rating".into(),
        desc: true,
        key: Key::Real(4.0),
        id: 2,
    };
    let cursor = URL_SAFE_NO_PAD.encode(serde_json::to_vec(&mark).unwrap());
    assert_eq!(real.after(&cursor).unwrap().key, Key::Real(4.0));
}

#[test]
fn the_direction_of_the_request_wins_over_the_default() {
    let o = |d| Order::new("year", "x", KeyType::Int, true, d);
    assert!(o(None).desc);
    assert!(!o(Some(Direction::Asc)).desc);
    assert!(o(Some(Direction::Desc)).desc);
}

#[test]
fn the_limit_stays_within_bounds() {
    assert_eq!(limit(None), DEFAULT_LIMIT);
    assert_eq!(limit(Some(0)), 1);
    assert_eq!(limit(Some(20)), 20);
    assert_eq!(limit(Some(9999)), MAX_LIMIT);
}
