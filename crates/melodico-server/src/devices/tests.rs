use super::device_name;

#[test]
fn browsers_and_systems_are_told_apart() {
    let cases = [
        (
            "Mozilla/5.0 (X11; Linux x86_64; rv:140.0) Gecko/20100101 Firefox/140.0",
            "Firefox · Linux",
            false,
        ),
        (
            "Mozilla/5.0 (Macintosh; Intel Mac OS X 10.15; rv:140.0) Gecko/20100101 Firefox/140.0",
            "Firefox · macOS",
            false,
        ),
        (
            "Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) AppleWebKit/605.1.15 \
             (KHTML, like Gecko) Version/18.0 Mobile/15E148 Safari/604.1",
            "Safari · iPhone",
            true,
        ),
        (
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) \
             Chrome/140.0.0.0 Safari/537.36",
            "Chrome · Windows",
            false,
        ),
        (
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) \
             Chrome/140.0.0.0 Safari/537.36 Edg/140.0.0.0",
            "Edge · Windows",
            false,
        ),
        (
            "Mozilla/5.0 (Linux; Android 15) AppleWebKit/537.36 (KHTML, like Gecko) \
             Chrome/140.0.0.0 Mobile Safari/537.36",
            "Chrome · Android",
            true,
        ),
    ];
    for (agent, expected, mobile) in cases {
        assert_eq!(
            device_name(agent),
            (Some(expected.to_owned()), mobile),
            "{agent}"
        );
    }
}

#[test]
fn an_unknown_agent_has_no_name() {
    assert_eq!(device_name(""), (None, false));
    assert_eq!(device_name("curl/8.0"), (None, false));
    assert_eq!(
        device_name("melodico Linux"),
        (Some("Linux".to_owned()), false)
    );
}
