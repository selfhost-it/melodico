use std::time::Duration;

use melodico_core::{
    db::testing::temp_db,
    metrics::{
        metrics,
        providers::{Call, Operation},
    },
};
use melodico_providers::lrclib::Lrclib;
use wiremock::{Mock, MockServer, ResponseTemplate, matchers::method};

#[tokio::test]
async fn cooldown_and_slow_body_are_distinct_and_cancellation_releases_the_gauge() {
    let (_dir, db) = temp_db().await;
    let server = MockServer::start().await;
    let api = Lrclib::at(server.uri().parse().unwrap()).unwrap();
    for response in [
        ResponseTemplate::new(429).insert_header("Retry-After", "1"),
        ResponseTemplate::new(404),
        ResponseTemplate::new(200).set_delay(Duration::from_secs(30)),
    ] {
        Mock::given(method("GET"))
            .respond_with(response)
            .up_to_n_times(1)
            .expect(1)
            .mount(&server)
            .await;
    }
    let mut call = Call::new(Operation::Lyrics);
    assert!(
        api.lookup_attempt("a", "b", None, 0, &mut call)
            .await
            .is_err()
    );
    call.backoff();
    assert!(
        metrics()
            .render(&db)
            .contains(r#"provider_inflight{service="lrclib"} 0"#)
    );
    assert!(
        api.lookup_attempt("a", "b", None, 0, &mut call)
            .await
            .unwrap()
            .is_none()
    );
    drop(call);

    {
        let request = api.lookup("a", "c", None, 0);
        tokio::pin!(request);
        tokio::select! {
            result = &mut request => panic!("unexpected reply {result:?}"),
            () = async {
                while server.received_requests().await.unwrap().len() < 3 {
                    tokio::time::sleep(Duration::from_millis(10)).await;
                }
            } => (),
        }
        assert!(
            metrics()
                .render(&db)
                .contains(r#"provider_inflight{service="lrclib"} 1"#)
        );
    }
    let text = metrics().render(&db);
    for line in [
        r#"provider_inflight{service="lrclib"} 0"#,
        r#"provider_throttle_seconds_count{service="lrclib"} 3"#,
        r#"provider_retries_total{service="lrclib",reason="rate_limit"} 1"#,
        r#"provider_operations_total{service="lrclib",operation="search",result="cancelled"} 1"#,
        r#"provider_operations_total{service="lrclib",operation="search",result="empty"} 1"#,
    ] {
        assert!(
            text.lines().any(|l| l == format!("melodico_{line}")),
            "missing {line} in {text}"
        );
    }
    assert_eq!(
        text.matches(r#"provider_operations_total{service="lrclib""#)
            .count(),
        2
    );
}
