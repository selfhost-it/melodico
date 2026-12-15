//! Requests to `/rest` for the tests of the Subsonic API.

use serde_json::Value;

use super::TestApp;
use super::schema::assert_valid;

/// The `subsonic-response` of `method` with `params`, in JSON.
pub async fn call(app: &TestApp, method: &str, params: &str) -> Value {
    let response = app.get(&format!("/rest/{method}?f=json&{params}")).await;
    assert_eq!(response.status(), 200);
    let body: Value = response.json().await.unwrap();
    body["subsonic-response"].clone()
}

/// `answer[field]`, once `answer` is ok and matches the `OpenSubsonic` schema of a success, and
/// `answer[field]` the schema `schema` ([`super::schema`]). An empty `field` checks the answer only.
pub fn checked(answer: &Value, field: &str, schema: &str) -> Value {
    assert_eq!(answer["status"], "ok", "{answer}");
    assert_valid("SubsonicResponse/SubsonicSuccessResponse", answer);
    if field.is_empty() {
        return Value::Null;
    }
    assert_valid(schema, &answer[field]);
    answer[field].clone()
}

/// [`checked`] on the answer of `method` with `params`, in JSON.
pub async fn valid(app: &TestApp, method: &str, params: &str, field: &str, schema: &str) -> Value {
    checked(&call(app, method, params).await, field, schema)
}

/// The ids of the items of `kind` in `found`; none when `found` has no such list.
pub fn ids_of(found: &Value, kind: &str) -> Vec<String> {
    found.get(kind).map_or_default(ids)
}

/// A new user with `role`, and the parameters of a request of its app.
pub async fn app_of(app: &TestApp, username: &str, role: &str) -> (i64, String) {
    let (id, client) = app.user(username, role).await;
    let (_, key) = app.app_key(&client).await;
    (id, format!("v=1.16.1&c=Symfonium&apiKey={key}"))
}

/// The ids of the items of `list`, an array.
pub fn ids(list: &Value) -> Vec<String> {
    let items = list
        .as_array()
        .unwrap_or_else(|| panic!("not a list: {list}"));
    items
        .iter()
        .map(|item| item["id"].as_str().unwrap().to_owned())
        .collect()
}
