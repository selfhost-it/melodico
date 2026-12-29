use super::destination;

#[test]
fn only_wildcards_map_to_loopback_and_keep_their_port() {
    for (listen, expected) in [
        ("0.0.0.0:4533", "127.0.0.1:4533"),
        ("[::]:8080", "[::1]:8080"),
        ("127.0.0.2:9876", "127.0.0.2:9876"),
        ("[2001:db8::1]:1234", "[2001:db8::1]:1234"),
    ] {
        assert_eq!(destination(listen.parse().unwrap()).to_string(), expected);
    }
}
