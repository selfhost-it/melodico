use super::*;
use serde_json::json;

#[test]
fn variant_optional_fields_and_references() {
    let mut entity = Entity {
        id: "OL1W".into(),
        aliases: vec![],
        fetched_at: 123,
        body: json!({
            "title":" Title ", "subtitle":null,"description":{"value":" text\r\nmore "},
            "authors":["ol1a",{"key":"/authors/OL2A"},{"author":{"key":"OL1A"}},null],
            "covers":[-1,4,0,4,3,null],"links":[{"url":"https://example.org/"},{"url":"javascript:test"}]
        }),
    };
    let w = work(&entity).unwrap();
    assert_eq!(w.title, "Title");
    assert_eq!(w.subtitle, None);
    assert_eq!(w.description.as_deref(), Some("text\nmore"));
    assert_eq!(w.author_ids, ["OL1A", "OL2A"]);
    assert_eq!(w.cover_ids, [4, 3]);
    assert_eq!(w.links.len(), 1);
    assert_eq!(w.links[0].title, "example.org");
    entity.body = json!({"name":"Jane","bio":" writer ","photos":[-1]});
    assert_eq!(author(&entity).unwrap().bio.as_deref(), Some("writer"));
    assert!(work(&entity).is_err());
    assert!(
        rating(&json!({"summary":{"average":null,"count":0}}))
            .unwrap()
            .is_none()
    );
}

#[test]
fn tolerant_dates_and_strict_ids() {
    for date in [
        "1970",
        "October 1, 1970",
        "c1970",
        "1970-03",
        "0999 1970 2000",
    ] {
        assert_eq!(year(date), Some(1970));
    }
    for date in ["unknown", "12345", "999", "2101"] {
        assert_eq!(year(date), None);
    }
    for k in ["OLW", "OL1M", "/books/OL1W", "OL-1W", "../OL1W"] {
        assert_eq!(id(k, 'W'), None);
    }
    let results=page(&json!({"numFound":4,"docs":[{"key":"OL1W"},{"key":"/works/OL1W","title":"A"},{"key":"ol1w","title":"B"},{}]}),"numFound","docs",work_summary).unwrap();
    assert_eq!(results.items.len(), 1);
    assert_eq!(results.items[0].title, "A");
}
