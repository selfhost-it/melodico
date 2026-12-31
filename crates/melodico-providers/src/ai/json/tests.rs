use std::sync::Mutex;
use std::time::Duration;

use melodico_core::{ai::Provider, metrics::providers::Call};
use serde::Deserialize;
use serde_json::json;

use super::complete_json;
use crate::ai::{AiError, BoxFuture, TextModel, TextRequest};

/// A model that gives its answers in order, and counts the calls.
struct Scripted(Mutex<Vec<Result<String, AiError>>>);

impl Scripted {
    fn new(answers: &[Result<&str, AiError>]) -> Self {
        let mut answers: Vec<_> = answers
            .iter()
            .map(|a| a.clone().map(str::to_owned))
            .collect();
        answers.reverse();
        Self(Mutex::new(answers))
    }

    fn left(&self) -> usize {
        self.0.lock().unwrap().len()
    }
}

impl TextModel for Scripted {
    fn provider(&self) -> Provider {
        Provider::OpenAi
    }

    fn attempt<'a>(
        &'a self,
        _: &'a TextRequest,
        _: &'a mut Call,
    ) -> BoxFuture<'a, Result<String, AiError>> {
        let answer = self.0.lock().unwrap().pop().expect("an answer left");
        Box::pin(async move { answer })
    }

    fn models(&self) -> BoxFuture<'_, Result<Vec<String>, AiError>> {
        Box::pin(async { Ok(vec!["scripted".to_owned()]) })
    }
}

#[derive(Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Playlist {
    name: String,
    tracks: Vec<u32>,
}

fn request() -> TextRequest {
    TextRequest {
        system: "Choose tracks.".into(),
        user: "Calm music".into(),
        schema_name: "playlist".into(),
        schema: json!({"type": "object"}),
        max_tokens: 500,
        timeout: Duration::from_secs(5),
    }
}

fn calm() -> Playlist {
    Playlist {
        name: "Calm".into(),
        tracks: vec![1, 2],
    }
}

#[tokio::test]
async fn a_valid_answer_is_parsed() {
    let model = Scripted::new(&[Ok(r#"{"name": "Calm", "tracks": [1, 2]}"#)]);
    assert_eq!(
        complete_json::<Playlist>(&model, &request()).await,
        Ok(calm())
    );
}

#[tokio::test]
async fn an_invalid_answer_is_asked_for_once_more() {
    for invalid in [
        r#"{"name": "Calm", "tracks": [1, 2"#,
        r#"{"name": "Calm", "tracks": ["a"]}"#,
        r#"{"name": "Calm"}"#,
    ] {
        let model = Scripted::new(&[Ok(invalid), Ok(r#"{"name": "Calm", "tracks": [1, 2]}"#)]);
        assert_eq!(
            complete_json::<Playlist>(&model, &request()).await,
            Ok(calm()),
            "{invalid}"
        );
        assert_eq!(model.left(), 0);
    }
}

#[tokio::test]
async fn two_invalid_answers_fail_and_no_third_is_asked() {
    let model = Scripted::new(&[
        Ok("Sure! Here it is"),
        Ok("{}"),
        Ok(r#"{"name": "Calm", "tracks": []}"#),
    ]);
    assert_eq!(
        complete_json::<Playlist>(&model, &request()).await,
        Err(AiError::InvalidOutput)
    );
    assert_eq!(model.left(), 1);
}

#[tokio::test]
async fn provider_errors_are_not_retried() {
    let model = Scripted::new(&[Err(AiError::Quota), Ok(r#"{"name": "Calm", "tracks": []}"#)]);
    assert_eq!(
        complete_json::<Playlist>(&model, &request()).await,
        Err(AiError::Quota)
    );
    assert_eq!(model.left(), 1);
}
