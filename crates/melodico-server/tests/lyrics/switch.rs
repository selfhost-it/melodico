use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::sync::{Notify, oneshot};
use wiremock::Request;

use super::{AUDIO, Mock, MockServer, ResponseTemplate, configure, json, method, request, setup};

#[test]
fn switching_to_database_during_the_second_local_read_prevents_the_copy() {
    // One blocking worker lets the fake provider pause the second local file read.
    // The async runtime and the database remain available to the admin request.
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .max_blocking_threads(1)
        .build()
        .unwrap()
        .block_on(async {
            tokio::time::timeout(Duration::from_secs(30), switch_while_reading())
                .await
                .unwrap();
        });
}

async fn switch_while_reading() {
    let server = MockServer::start().await;
    let (app, _, client) = setup(&server, None).await;
    let (_, admin) = app.user("ada-admin", "admin").await;
    configure(&app, "automatic", "album").await;
    let (release, wait) = oneshot::channel::<()>();
    let wait = Mutex::new(Some(wait));
    let handle = tokio::runtime::Handle::current();
    let paused = Arc::new(Notify::new());
    let signal = paused.clone();
    Mock::given(method("GET"))
        .respond_with(move |_: &Request| {
            let wait = wait.lock().unwrap().take().unwrap();
            let ready = signal.clone();
            handle.spawn_blocking(move || {
                ready.notify_one();
                let _ = wait.blocking_recv();
            });
            ResponseTemplate::new(200)
                .set_body_json(json!({"instrumental":false,"plainLyrics":"sample"}))
        })
        .expect(1)
        .mount(&server)
        .await;

    let switch = async {
        paused.notified().await;
        // The first read has returned. A second permit can only have been taken
        // after the post-provider settings snapshot and stays held until release.
        while app.state.lyrics.reads.available_permits() == 2 {
            tokio::task::yield_now().await;
        }
        let response = admin
            .put(app.url("/api/admin/settings"))
            .header("sec-fetch-site", "same-origin")
            .json(&json!({"storage":{"music":{"lyrics":"data"}}}))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 200);
        release.send(()).unwrap();
    };
    let (result, ()) = tokio::join!(request(&app, &client, "play"), switch);
    assert_eq!(result["status"], "found");
    assert!(!app.music_dir().join(AUDIO).with_extension("txt").exists());
    assert_eq!(request(&app, &client, "read").await, result);
    app.stop().await;
}
