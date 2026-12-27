use std::pin::pin;

use futures_util::{FutureExt, StreamExt};
use melodico_core::access::{Access, Libraries, Permissions, Quality, Role};
use melodico_core::db::Db;
use melodico_core::events::{Audience, CAPACITY, Event, Events};
use melodico_core::sessions::{self, NewSession};
use melodico_core::users::{self, NewUser};
use serde_json::json;
use tokio_util::sync::CancellationToken;

use super::{Watch, sign_out_token, visible};
use crate::Signouts;
use crate::auth::CurrentUser;
use crate::session::{Session, now};

const USER: CurrentUser = CurrentUser {
    user_id: 1,
    access: Access {
        role: Role::User,
        permissions: Permissions::NONE,
        libraries: Libraries::ALL,
        max_quality: Quality::Original,
    },
};

/// A database with the user `giulia` (id 1, `role`) and no session yet.
async fn database(dir: &tempfile::TempDir, role: &str) -> Db {
    let db = Db::open(dir.path()).await.unwrap();
    let user = NewUser {
        username: "giulia",
        display_name: "Giulia",
        role,
        password_hash: None,
    };
    assert_eq!(users::create(&db, user).await.unwrap(), USER.user_id);
    db
}

/// A new session of the user.
async fn sign_in(db: &Db) -> Session {
    let (_, id) = sessions::new_token();
    let new = NewSession {
        user_id: USER.user_id,
        remember: false,
        ip: None,
        user_agent: None,
        client_label: None,
        auth_method: "password",
    };
    sessions::create(db, &id, new, now()).await.unwrap();
    Session {
        id,
        user_id: USER.user_id,
    }
}

/// The user as the middleware signs in `session`: with the rights the database gives.
async fn viewer(db: &Db, session: &Session) -> CurrentUser {
    let active = sessions::active(db, &session.id, now())
        .await
        .unwrap()
        .unwrap();
    CurrentUser {
        access: active.access,
        ..USER
    }
}

/// What keeps the stream of `session` going.
async fn watch(db: &Db, signouts: &Signouts, session: Session) -> Watch {
    Watch {
        token: sign_out_token(db, signouts, &session).await.unwrap(),
        db: db.clone(),
        signouts: signouts.clone(),
        session,
    }
}

/// The data of the next event, or `None` once the stream has ended.
async fn next(stream: &mut (impl futures_util::Stream<Item = Event> + Unpin)) -> Option<String> {
    stream.next().await.map(|event| event.data.to_string())
}

#[tokio::test]
async fn a_client_that_falls_behind_is_disconnected_to_reload() {
    let dir = tempfile::tempdir().unwrap();
    let db = database(&dir, "user").await;
    let signouts = Signouts::new(CancellationToken::new());
    let watch = watch(&db, &signouts, sign_in(&db).await).await;
    let events = Events::default();
    let mut stream = pin!(visible(events.subscribe(), USER, watch));
    events.publish("library.changed", Audience::All, &json!({ "n": 0 }));
    assert_eq!(next(&mut stream).await.as_deref(), Some(r#"{"n":0}"#));
    for n in 1..=CAPACITY + 1 {
        events.publish("library.changed", Audience::All, &json!({ "n": n }));
    }
    assert!(stream.next().await.is_none());
    db.close().await;
}

#[tokio::test]
async fn the_stream_ends_when_the_server_stops() {
    let dir = tempfile::tempdir().unwrap();
    let db = database(&dir, "user").await;
    let stopping = CancellationToken::new();
    let signouts = Signouts::new(stopping.clone());
    let watch = watch(&db, &signouts, sign_in(&db).await).await;
    let events = Events::default();
    let mut stream = pin!(visible(events.subscribe(), USER, watch));
    stopping.cancel();
    assert!(stream.next().await.is_none());
    db.close().await;
}

#[tokio::test]
async fn a_sign_out_ends_the_stream_of_its_session_only() {
    let dir = tempfile::tempdir().unwrap();
    let db = database(&dir, "user").await;
    let signouts = Signouts::new(CancellationToken::new());
    let (here, there) = (sign_in(&db).await, sign_in(&db).await);
    let events = Events::default();
    let user = viewer(&db, &here).await;
    let mut stays = pin!(visible(
        events.subscribe(),
        user,
        watch(&db, &signouts, here).await
    ));
    let ended = there.id.clone();
    let mut goes = pin!(visible(
        events.subscribe(),
        user,
        watch(&db, &signouts, there).await
    ));

    // As `POST /api/auth/logout` in the other window: revoke, then cancel the token of the user.
    assert!(sessions::revoke(&db, USER.user_id, &ended).await.unwrap());
    signouts.sign_out(USER.user_id);
    assert!(goes.next().await.is_none());
    events.publish("library.changed", Audience::All, &json!({ "n": 1 }));
    assert_eq!(next(&mut stays).await.as_deref(), Some(r#"{"n":1}"#));

    // A second sign-out finds the new token of the session that stays. The rights are the same, so
    // the stream sends no `rights.changed`.
    signouts.sign_out(USER.user_id);
    events.publish("library.changed", Audience::All, &json!({ "n": 2 }));
    assert_eq!(next(&mut stays).await.as_deref(), Some(r#"{"n":2}"#));
    db.close().await;
}

/// Two sign-outs of the user overlap while a stream checks its session: the second one cancels the token that
/// the stream has just taken, and the stream of the session that stays goes on.
#[tokio::test]
async fn overlapping_sign_outs_do_not_end_the_stream_of_a_valid_session() {
    let dir = tempfile::tempdir().unwrap();
    let db = database(&dir, "user").await;
    let signouts = Signouts::new(CancellationToken::new());
    let session = sign_in(&db).await;
    let user = viewer(&db, &session).await;
    let watch = watch(&db, &signouts, session).await;
    let events = Events::default();
    let mut stream = pin!(visible(events.subscribe(), user, watch));

    // Every read connection is taken, so the check of the session waits until the second sign-out has come.
    let mut taken = Vec::new();
    for _ in 0..db.read().options().get_max_connections() {
        taken.push(db.read().acquire().await.unwrap());
    }
    signouts.sign_out(USER.user_id);
    assert!(stream.next().now_or_never().is_none(), "still checking");
    signouts.sign_out(USER.user_id);
    drop(taken);
    events.publish("library.changed", Audience::All, &json!({ "n": 1 }));
    assert_eq!(next(&mut stream).await.as_deref(), Some(r#"{"n":1}"#));
    db.close().await;
}

#[tokio::test]
async fn a_stream_goes_on_with_the_new_rights_of_its_user() {
    let dir = tempfile::tempdir().unwrap();
    let db = database(&dir, "admin").await;
    let signouts = Signouts::new(CancellationToken::new());
    let admin = CurrentUser {
        access: Access {
            role: Role::Admin,
            ..USER.access
        },
        ..USER
    };
    let watch = watch(&db, &signouts, sign_in(&db).await).await;
    let events = Events::default();
    let mut stream = pin!(visible(events.subscribe(), admin, watch));

    // As `PATCH /api/admin/users/{id}`: the admin becomes a user.
    sqlx::query("UPDATE users SET role = 'user' WHERE id = ?")
        .bind(USER.user_id)
        .execute(db.write())
        .await
        .unwrap();
    signouts.sign_out(USER.user_id);
    events.publish(
        "job.progress",
        Audience::Admins,
        &json!({ "for": "admins" }),
    );
    events.publish("library.changed", Audience::All, &json!({ "for": "all" }));
    let changed = stream.next().await.unwrap();
    assert_eq!(changed.name, "rights.changed");
    assert_eq!(changed.audience, Audience::User(USER.user_id));
    assert_eq!(next(&mut stream).await.as_deref(), Some(r#"{"for":"all"}"#));
    db.close().await;
}

#[tokio::test]
async fn a_stream_whose_session_ends_before_it_starts_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let db = database(&dir, "user").await;
    let signouts = Signouts::new(CancellationToken::new());
    let session = sign_in(&db).await;
    let token = sign_out_token(&db, &signouts, &session).await.unwrap();
    assert!(!token.is_cancelled());

    // The session ends after the middleware has checked it, before the stream takes its token.
    assert!(
        sessions::revoke(&db, USER.user_id, &session.id)
            .await
            .unwrap()
    );
    signouts.sign_out(USER.user_id);
    assert!(token.is_cancelled());
    let refused = sign_out_token(&db, &signouts, &session).await.unwrap_err();
    assert_eq!(refused.status, 401);
    db.close().await;
}
