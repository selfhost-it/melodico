use super::{Limits, Reached, limits, take, used};
use crate::ai::Function::{CoverImage, CoverPrompt, SmartFromText, TrackMatch};
use crate::db::Db;
use crate::db::testing::temp_db;
use crate::settings;
use crate::users::{self, NewUser};

const DAY: &str = "2026-12-10";

async fn user(db: &Db, username: &str) -> i64 {
    let user = NewUser {
        username,
        display_name: username,
        role: "user",
        password_hash: None,
    };
    users::create(db, user).await.unwrap()
}

fn limits_of(user_text: u32, user_images: u32, server_text: u32, server_images: u32) -> Limits {
    Limits {
        user_text,
        user_images,
        server_text,
        server_images,
    }
}

#[tokio::test]
async fn the_limits_are_the_defaults_until_an_admin_sets_them() {
    let (_dir, db) = temp_db().await;
    assert_eq!(limits(&db).await, limits_of(50, 10, 500, 100));
    let set = limits_of(5, 1, 20, 2);
    let value = serde_json::to_string(&set).unwrap();
    settings::save(&db, &[(super::LIMITS_KEY, value)])
        .await
        .unwrap();
    assert_eq!(limits(&db).await, set);
    let broken = r#"{"user_text": -1}"#.to_owned();
    settings::save(&db, &[(super::LIMITS_KEY, broken)])
        .await
        .unwrap();
    assert_eq!(limits(&db).await, Limits::default());
}

#[tokio::test]
async fn a_user_reaches_the_limit_of_each_function_for_the_day() {
    let (_dir, db) = temp_db().await;
    let anna = user(&db, "anna").await;
    let limits = limits_of(2, 1, 100, 100);
    for _ in 0..2 {
        assert_eq!(
            take(&db, anna, TrackMatch, DAY, limits).await.unwrap(),
            Ok(())
        );
    }
    let third = take(&db, anna, TrackMatch, DAY, limits).await.unwrap();
    assert_eq!(third, Err(Reached::User));
    assert_eq!(used(&db, anna, TrackMatch, DAY).await.unwrap(), 2);
    // Another function has its own count; images have their own limit.
    assert_eq!(
        take(&db, anna, SmartFromText, DAY, limits).await.unwrap(),
        Ok(())
    );
    assert_eq!(
        take(&db, anna, CoverImage, DAY, limits).await.unwrap(),
        Ok(())
    );
    let image = take(&db, anna, CoverImage, DAY, limits).await.unwrap();
    assert_eq!(image, Err(Reached::User));
    // A new day starts from 0.
    let tomorrow = take(&db, anna, TrackMatch, "2026-12-11", limits)
        .await
        .unwrap();
    assert_eq!(tomorrow, Ok(()));
    // 0 turns a function off.
    let off = take(&db, anna, CoverPrompt, DAY, limits_of(0, 1, 100, 100)).await;
    assert_eq!(off.unwrap(), Err(Reached::User));
}

#[tokio::test]
async fn the_server_limit_counts_every_user_with_text_and_images_apart() {
    let (_dir, db) = temp_db().await;
    let (anna, bruno) = (user(&db, "anna").await, user(&db, "bruno").await);
    let limits = limits_of(10, 10, 3, 1);
    assert_eq!(
        take(&db, anna, TrackMatch, DAY, limits).await.unwrap(),
        Ok(())
    );
    assert_eq!(
        take(&db, bruno, SmartFromText, DAY, limits).await.unwrap(),
        Ok(())
    );
    assert_eq!(
        take(&db, bruno, CoverPrompt, DAY, limits).await.unwrap(),
        Ok(())
    );
    let fourth = take(&db, anna, CoverPrompt, DAY, limits).await.unwrap();
    assert_eq!(fourth, Err(Reached::Server));
    assert_eq!(
        take(&db, anna, CoverImage, DAY, limits).await.unwrap(),
        Ok(())
    );
    let image = take(&db, bruno, CoverImage, DAY, limits).await.unwrap();
    assert_eq!(image, Err(Reached::Server));
    let tomorrow = take(&db, anna, CoverPrompt, "2026-12-11", limits)
        .await
        .unwrap();
    assert_eq!(tomorrow, Ok(()));
}

#[tokio::test]
async fn concurrent_calls_never_go_over_the_limits() {
    let (_dir, db) = temp_db().await;
    let mut users = Vec::new();
    for name in ["anna", "bruno", "carla"] {
        users.push(user(&db, name).await);
    }
    let limits = limits_of(4, 10, 10, 10);
    let calls = (0..60).map(|i| {
        let (db, user) = (db.clone(), users[i % 3]);
        tokio::spawn(async move { take(&db, user, TrackMatch, DAY, limits).await.unwrap() })
    });
    let mut taken = 0;
    for call in calls.collect::<Vec<_>>() {
        taken += usize::from(call.await.unwrap().is_ok());
    }
    // The users may take 4 each, 12 in all: the server stops them at 10.
    assert_eq!(taken, 10);
    let mut total = 0;
    for user in users {
        let count = used(&db, user, TrackMatch, DAY).await.unwrap();
        assert!(count <= 4, "{count}");
        total += count;
    }
    assert_eq!(total, 10);
}

#[tokio::test]
async fn the_counters_go_with_their_user() {
    let (_dir, db) = temp_db().await;
    let anna = user(&db, "anna").await;
    take(&db, anna, TrackMatch, DAY, Limits::default())
        .await
        .unwrap()
        .unwrap();
    users::delete(&db, anna).await.unwrap();
    let rows = sqlx::query_scalar!("SELECT COUNT(*) FROM ai_usage")
        .fetch_one(db.read())
        .await
        .unwrap();
    assert_eq!(rows, 0);
}

#[tokio::test]
async fn returning_a_call_releases_both_limits_and_removes_the_last_reservation() {
    let (_dir, db) = temp_db().await;
    let anna = user(&db, "anna").await;
    let bruno = user(&db, "bruno").await;
    let limits = limits_of(1, 2, 1, 2);
    for _ in 0..2 {
        take(&db, anna, CoverImage, DAY, limits)
            .await
            .unwrap()
            .unwrap();
    }
    assert_eq!(
        take(&db, bruno, CoverImage, DAY, limits).await.unwrap(),
        Err(Reached::Server)
    );
    super::give_back(&db, anna, CoverImage, DAY).await.unwrap();
    assert_eq!(used(&db, anna, CoverImage, DAY).await.unwrap(), 1);
    take(&db, bruno, CoverImage, DAY, limits)
        .await
        .unwrap()
        .unwrap();
    super::give_back(&db, anna, CoverImage, DAY).await.unwrap();
    assert_eq!(used(&db, anna, CoverImage, DAY).await.unwrap(), 0);
    assert_eq!(used(&db, bruno, CoverImage, DAY).await.unwrap(), 1);
    take(&db, anna, CoverImage, DAY, limits)
        .await
        .unwrap()
        .unwrap();
}
