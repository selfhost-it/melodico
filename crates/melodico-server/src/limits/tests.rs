use std::net::IpAddr;
use std::time::Duration;

use tokio::time::advance;

use super::{
    FIRST_DELAY, IP_MAX, KNOWN_FOR, Limits, MAX_DELAY, USER_FREE, Verdict, WINDOW, refusal,
};

fn ip(text: &str) -> IpAddr {
    text.parse().unwrap()
}

const NO_WAIT: Verdict = Verdict::Wait(Duration::ZERO);

#[tokio::test(start_paused = true)]
async fn a_username_waits_longer_after_5_failures() {
    let limits = Limits::default();
    let home = ip("192.0.2.1");
    for _ in 0..USER_FREE {
        assert_eq!(limits.check(home, "giulia"), NO_WAIT);
    }
    let mut delays = Vec::new();
    for n in 0..6 {
        let from = if n % 2 == 0 { home } else { ip("198.51.100.7") };
        let username = if n % 2 == 0 { "GIULIA" } else { "Giulia" };
        let Verdict::Wait(delay) = limits.check(from, username) else {
            panic!("refused")
        };
        delays.push(delay.as_secs());
        // One attempt after the other: each starts when its delay is over.
        advance(delay).await;
    }
    assert_eq!(delays, [1, 2, 4, 8, 16, 16]);
    assert_eq!(FIRST_DELAY.as_secs(), delays[0]);
    assert_eq!(MAX_DELAY.as_secs(), delays[5]);
    assert_eq!(
        limits.check(home, "marco"),
        NO_WAIT,
        "other usernames are free"
    );
}

#[tokio::test(start_paused = true)]
async fn failures_count_for_15_minutes_and_a_sign_in_clears_those_of_the_username() {
    let limits = Limits::default();
    let home = ip("192.0.2.1");
    for _ in 0..USER_FREE {
        limits.check(home, "giulia");
    }
    advance(Duration::from_secs(899)).await;
    assert_eq!(limits.check(home, "giulia"), Verdict::Wait(FIRST_DELAY));
    // The first 5 failures leave the window; the attempt that waited counts from its start.
    advance(Duration::from_secs(1)).await;
    assert_eq!(limits.check(home, "giulia"), NO_WAIT);

    for _ in 0..USER_FREE {
        limits.check(home, "giulia");
    }
    limits.succeeded(home, "Giulia");
    assert_eq!(limits.check(home, "giulia"), NO_WAIT);
}

#[tokio::test(start_paused = true)]
async fn an_address_with_20_failures_is_refused_until_the_oldest_leaves_the_window() {
    let limits = Limits::default();
    let away = ip("203.0.113.9");
    for n in 0..IP_MAX {
        assert!(matches!(
            limits.check(away, &format!("user{n}")),
            Verdict::Wait(_)
        ));
        advance(Duration::from_secs(10)).await;
    }
    // The oldest failure is 200 s old: it leaves the window of 15 minutes in 700 s.
    assert_eq!(WINDOW, Duration::from_mins(15));
    assert_eq!(
        limits.check(away, "anyone"),
        Verdict::Refuse(Duration::from_secs(700))
    );
    assert_eq!(
        limits.check(ip("192.0.2.1"), "anyone"),
        NO_WAIT,
        "other addresses are free"
    );
    advance(Duration::from_secs(700)).await;
    assert_eq!(limits.check(away, "anyone"), NO_WAIT);
}

#[tokio::test(start_paused = true)]
async fn an_ipv6_client_counts_as_its_64_network() {
    let limits = Limits::default();
    for n in 0..IP_MAX {
        limits.check(ip(&format!("2001:db8:1:2::{n:x}")), &format!("user{n}"));
    }
    assert!(matches!(
        limits.check(ip("2001:db8:1:2:ffff::1"), "x"),
        Verdict::Refuse(_)
    ));
    assert_eq!(limits.check(ip("2001:db8:1:3::1"), "x"), NO_WAIT);
}

#[tokio::test(start_paused = true)]
async fn attempts_in_parallel_from_an_address_stop_at_20() {
    let limits = Limits::default();
    let away = ip("203.0.113.9");
    // Every attempt is let through or refused before any of them ends.
    let verdicts: Vec<Verdict> = (0..25)
        .map(|n| limits.check(away, &format!("user{n}")))
        .collect();
    let refused = verdicts
        .iter()
        .filter(|verdict| matches!(verdict, Verdict::Refuse(_)))
        .count();
    assert_eq!(refused, 25 - IP_MAX);
    assert!(verdicts[..IP_MAX].iter().all(|v| *v == NO_WAIT));
    limits.succeeded(away, "user0");
    assert_eq!(
        limits.check(away, "user0"),
        NO_WAIT,
        "a sign-in takes back the failure its attempt counted"
    );
    assert!(matches!(limits.check(away, "user0"), Verdict::Refuse(_)));
}

#[tokio::test(start_paused = true)]
async fn the_delays_of_attempts_in_parallel_on_a_username_add_up() {
    let limits = Limits::default();
    let home = ip("192.0.2.1");
    let waits: Vec<Option<u64>> = (0..USER_FREE + 6)
        .map(|_| match limits.check(home, "giulia") {
            Verdict::Wait(wait) => Some(wait.as_secs()),
            Verdict::Refuse(_) => None,
        })
        .collect();
    // Each attempt starts when the one before it has waited its delay: 1, 2, 4, 8 s; one that
    // would wait more than 16 s is refused.
    let refused = None;
    let waits_expected = [0, 0, 0, 0, 0, 1, 3, 7, 15].map(Some);
    assert_eq!(waits[..9], waits_expected);
    assert_eq!(waits[9..], [refused, refused]);
}

#[tokio::test(start_paused = true)]
async fn many_addresses_get_one_attempt_on_a_username_each_longest_delay() {
    let limits = Limits::default();
    let mut let_through = 0;
    for n in 0..5 {
        let away = ip(&format!("203.0.113.{n}"));
        for _ in 0..IP_MAX {
            if matches!(limits.check(away, "admin"), Verdict::Wait(_)) {
                let_through += 1;
            }
        }
    }
    // 5 free, then those that start within 16 s: after 1, 3, 7 and 15 s.
    assert_eq!(let_through, USER_FREE + 4);
    assert!(MAX_DELAY < crate::API_TIMEOUT);
    let owner = ip("192.0.2.1");
    assert_eq!(
        limits.check(owner, "admin"),
        Verdict::Refuse(Duration::from_secs(15))
    );
    advance(Duration::from_secs(15)).await;
    assert_eq!(
        limits.check(owner, "admin"),
        Verdict::Wait(MAX_DELAY),
        "the owner still gets to sign in before the API timeout"
    );
    assert!(matches!(limits.check(owner, "admin"), Verdict::Refuse(_)));
    advance(MAX_DELAY).await;
    assert!(matches!(limits.check(owner, "admin"), Verdict::Wait(_)));
}

#[tokio::test(start_paused = true)]
async fn a_network_that_signed_in_as_the_user_is_never_refused_on_it() {
    let limits = Limits::default();
    let owner = ip("2001:db8:1:2::5");
    assert_eq!(limits.check(owner, "admin"), NO_WAIT);
    limits.succeeded(owner, "admin");
    // Attackers keep the queue of the username past the longest delay.
    for n in 0..5 {
        for _ in 0..IP_MAX {
            let _ = limits.check(ip(&format!("203.0.113.{n}")), "admin");
        }
    }
    assert!(matches!(
        limits.check(ip("192.0.2.1"), "admin"),
        Verdict::Refuse(_)
    ));
    let same_network = ip("2001:db8:1:2::77");
    for _ in 0..3 {
        assert_eq!(
            limits.check(same_network, "admin"),
            Verdict::Wait(MAX_DELAY)
        );
    }
    assert!(
        matches!(limits.check(owner, "giulia"), Verdict::Wait(_)),
        "known for admin only"
    );
    advance(KNOWN_FOR).await;
    for _ in 0..USER_FREE + 4 {
        let _ = limits.check(ip("203.0.113.9"), "admin");
    }
    assert!(
        matches!(limits.check(owner, "admin"), Verdict::Refuse(_)),
        "known for a while only"
    );
}

#[test]
fn a_refusal_is_429_with_retry_after_in_whole_seconds() {
    let response = refusal(Duration::from_millis(700_200));
    assert_eq!(response.status(), 429);
    assert_eq!(response.headers()["retry-after"], "701");
    assert_eq!(refusal(Duration::ZERO).headers()["retry-after"], "1");
}

#[tokio::test(start_paused = true)]
async fn an_attempt_without_a_username_counts_for_the_address_only() {
    let limits = Limits::default();
    let home = ip("192.0.2.1");
    for _ in 0..IP_MAX - 1 {
        assert_eq!(limits.check_address(home), NO_WAIT);
    }
    assert_eq!(
        limits.check(home, "giulia"),
        NO_WAIT,
        "no username slowed down"
    );
    assert!(matches!(limits.check_address(home), Verdict::Refuse(_)));
    assert_eq!(limits.check_address(ip("198.51.100.7")), NO_WAIT);
}
