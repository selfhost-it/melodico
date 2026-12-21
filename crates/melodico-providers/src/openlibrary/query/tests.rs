use super::{Query::*, parse};
#[test]
fn direct_and_word_queries() {
    for s in [
        "isbn: 978-0-14-032872-1",
        "https://openlibrary.org/isbn/9780140328721",
    ] {
        assert_eq!(parse(s), Isbn("9780140328721".into()));
    }
    assert_eq!(parse("0-8044-2957-x"), Isbn("080442957X".into()));
    assert_eq!(parse("0140328726"), Isbn("0140328726".into()));
    for s in ["OL7W", "ol7w", "openlibrary.org/works/OL7W/foo"] {
        assert_eq!(parse(s), Work("OL7W".into()));
    }
    assert_eq!(
        parse("https://openlibrary.org/books/OL2M.json"),
        Edition("OL2M".into())
    );
    for s in [
        "9780140328722",
        "0140328727",
        "Fox",
        "https://example.org/books/OL2M",
        "OLW",
        "OL123A",
    ] {
        assert_eq!(parse(s), Words(s.into()));
    }
}
