use argon2::{Algorithm, Argon2, Params, PasswordHasher, Version};

use super::{
    AT_ONCE, Verified, Weak, check, hash, hash_blocking, one_at_a_time, verify, verify_blocking,
};

#[test]
fn a_hash_verifies_its_password_only() {
    let stored = hash("correct horse battery");
    assert!(
        stored.starts_with("$argon2id$v=19$m=19456,t=2,p=1$"),
        "{stored}"
    );
    assert_ne!(
        hash("correct horse battery"),
        stored,
        "a new salt each time"
    );
    assert_eq!(
        verify("correct horse battery", Some(&stored)),
        Verified::Right { rehash: false }
    );
    assert_eq!(
        verify("correct horse batterY", Some(&stored)),
        Verified::Wrong
    );
    assert_eq!(verify("", Some(&stored)), Verified::Wrong);
    assert_eq!(
        verify("correct horse battery", Some("not a hash")),
        Verified::Wrong
    );
}

#[test]
fn without_a_hash_the_answer_is_wrong() {
    assert_eq!(verify("anything at all", None), Verified::Wrong);
}

#[test]
fn a_hash_with_other_parameters_is_replaced() {
    let params = Params::new(8 * 1024, 1, 1, None).unwrap();
    let old = Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password(b"correct horse battery")
        .unwrap()
        .to_string();
    assert_eq!(
        verify("correct horse battery", Some(&old)),
        Verified::Right { rehash: true }
    );
    let argon2i = Argon2::new(Algorithm::Argon2i, Version::V0x13, Params::default())
        .hash_password(b"correct horse battery")
        .unwrap()
        .to_string();
    assert_eq!(
        verify("correct horse battery", Some(&argon2i)),
        Verified::Right { rehash: true }
    );
}

#[test]
fn a_new_password_has_10_to_128_characters_and_is_not_the_username() {
    assert_eq!(check("123456789", "giulia"), Err(Weak::TooShort));
    assert_eq!(check("1234567890", "giulia"), Ok(()));
    // Characters, not bytes: 10 accented letters are 20 bytes.
    assert_eq!(check("èèèèèèèèè", "giulia"), Err(Weak::TooShort));
    assert_eq!(check("èèèèèèèèèè", "giulia"), Ok(()));
    assert_eq!(check(&"a".repeat(128), "giulia"), Ok(()));
    assert_eq!(check(&"a".repeat(129), "giulia"), Err(Weak::TooLong));
    assert_eq!(
        check("Giulia.Rossi", "giulia.rossi"),
        Err(Weak::SameAsUsername)
    );
}

#[tokio::test]
async fn hashing_and_verifying_run_on_blocking_threads() {
    let stored = hash_blocking("correct horse battery".to_owned()).await;
    let verified = verify_blocking("correct horse battery".to_owned(), Some(stored)).await;
    assert_eq!(verified, Verified::Right { rehash: false });
}

#[tokio::test]
async fn a_hash_waits_while_every_core_hashes() {
    let all = u32::try_from(AT_ONCE.available_permits()).unwrap();
    let busy = AT_ONCE.acquire_many(all).await.unwrap();
    let waiting = tokio::spawn(verify_blocking("correct horse battery".to_owned(), None));
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    assert!(!waiting.is_finished(), "a hash ran past the limit");
    drop(busy);
    assert_eq!(waiting.await.unwrap(), Verified::Wrong);
}

#[tokio::test]
async fn a_cancelled_caller_leaves_the_turn_to_its_hash() {
    let all = u32::try_from(AT_ONCE.available_permits()).unwrap();
    let busy = AT_ONCE.acquire_many(all - 1).await.unwrap();
    let (go, wait) = std::sync::mpsc::channel::<()>();
    let caller = tokio::spawn(one_at_a_time(move || wait.recv().ok()));
    while AT_ONCE.available_permits() > 0 {
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    caller.abort();
    assert!(caller.await.unwrap_err().is_cancelled());
    assert_eq!(
        AT_ONCE.available_permits(),
        0,
        "the work still holds its turn"
    );
    go.send(()).unwrap();
    while AT_ONCE.available_permits() == 0 {
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    drop(busy);
}
