use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use super::table;

/// The routes outside the API: the health check and the web app of `lib.rs`, the metrics, on their
/// own listener, and the API of the apps, which signs in with their keys and checks their rights
/// itself. A fallback goes by the name of its handler.
const OUTSIDE_THE_API: [(&str, &str); 9] = [
    ("lib.rs", "spa::serve"),
    ("lib.rs", "/healthz"),
    ("metrics.rs", "/metrics"),
    ("subsonic.rs", "/rest/{method}"),
    ("subsonic.rs", "/rest/stream"),
    ("subsonic.rs", "/rest/stream.view"),
    ("subsonic.rs", "/rest/download"),
    ("subsonic.rs", "/rest/download.view"),
    ("subsonic.rs", "/rest/radio/{key}/{station}"),
];

fn sources(dir: &Path, found: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            sources(&path, found);
        } else if path.extension().is_some_and(|e| e == "rs") {
            found.push(path);
        }
    }
}

/// The first argument of each call that adds an endpoint to a router in `text`, as written.
fn routes_in(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    for call in [
        ".route(",
        ".route_service(",
        ".nest_service(",
        ".fallback(",
        ".fallback_service(",
    ] {
        for (at, _) in text.match_indices(call) {
            let rest = text[at + call.len()..].trim_start();
            let end = rest.find([',', ')']).unwrap_or(rest.len());
            found.push(rest[..end].trim().to_owned());
        }
    }
    found
}

#[test]
fn every_route_of_the_api_is_in_the_table() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    sources(&src, &mut files);
    let mut outside = Vec::new();
    for file in files {
        let name = file
            .strip_prefix(&src)
            .unwrap()
            .to_string_lossy()
            .into_owned();
        if name == "routes.rs" || name.ends_with("tests.rs") {
            continue;
        }
        let text = fs::read_to_string(&file).unwrap();
        for route in routes_in(&text) {
            let known = OUTSIDE_THE_API.iter().any(|(file, path)| {
                name == *file && (route == format!("{path:?}") || route == *path)
            });
            if !known {
                outside.push(format!("{name}: {route}"));
            }
        }
    }
    assert!(
        outside.is_empty(),
        "routes without a requirement; declare them in routes.rs: {outside:?}"
    );
}

#[test]
fn the_scan_finds_a_route_added_elsewhere() {
    let text = r#"Router::new().route("/radio", get(radio)).route_service(
        "/x", service).nest_service("/covers", dir).fallback(missing)
        .fallback_service(spa)"#;
    assert_eq!(
        routes_in(text),
        [r#""/radio""#, r#""/x""#, r#""/covers""#, "missing", "spa"]
    );
}

#[test]
fn each_route_is_declared_once() {
    let mut seen = HashSet::new();
    for route in table() {
        assert!(route.path.starts_with('/'), "{}", route.path);
        assert!(
            seen.insert((route.method.clone(), route.path)),
            "{} {} twice",
            route.method,
            route.path
        );
    }
}
