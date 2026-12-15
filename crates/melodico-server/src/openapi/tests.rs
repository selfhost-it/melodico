use std::collections::BTreeSet;

use super::document;
use crate::routes::table;

/// `web/openapi.json`, the snapshot of the schema; the web app generates its types from it.
fn snapshot() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../web/openapi.json")
}

#[test]
fn every_route_of_the_table_is_in_the_schema_and_nothing_else() {
    let routes: BTreeSet<(String, String)> = table()
        .iter()
        .map(|r| (r.method.as_str().to_lowercase(), format!("/api{}", r.path)))
        .collect();
    let schema = serde_json::to_value(document()).unwrap();
    let mut documented = BTreeSet::new();
    for (path, item) in schema["paths"].as_object().unwrap() {
        for method in item.as_object().unwrap().keys() {
            documented.insert((method.clone(), path.clone()));
        }
    }
    assert_eq!(documented, routes);
}

#[test]
fn the_schema_is_valid_openapi_3_1_and_matches_its_snapshot() {
    let json = serde_json::to_string_pretty(&document()).unwrap() + "\n";
    let spec = oas3::from_json(&json).expect("a valid OpenAPI document");
    assert_eq!(spec.openapi, "3.1.0");
    let schemas = spec.components.unwrap().schemas;
    for (at, _) in json.match_indices("\"#/components/schemas/") {
        let name = json[at + 22..].split('"').next().unwrap();
        assert!(schemas.contains_key(name), "no schema {name}");
    }
    if std::env::var_os("UPDATE_OPENAPI").is_some() {
        std::fs::write(snapshot(), &json).unwrap();
    }
    let saved = std::fs::read_to_string(snapshot()).unwrap_or_default();
    assert!(
        saved == json,
        "the schema changed: if on purpose, run pnpm --dir web gen:api and commit web/openapi.json \
         and web/src/lib/api/schema.d.ts"
    );
}
