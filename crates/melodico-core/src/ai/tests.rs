use super::{
    Assignment, Function, Provider, accept, accepted, acks, assign, assignment, assignments,
    revoke, unassign,
};
use crate::db::testing::temp_db;
use crate::users::{self, NewUser};

async fn admin(db: &crate::db::Db) -> i64 {
    let user = NewUser {
        username: "admin",
        display_name: "Admin",
        role: "admin",
        password_hash: None,
    };
    users::create(db, user).await.unwrap()
}

#[test]
fn names_round_trip_and_only_openai_and_google_make_images() {
    for provider in Provider::ALL {
        assert_eq!(Provider::parse(provider.as_str()), Some(provider));
        let json = serde_json::to_value(provider).unwrap();
        assert_eq!(json, provider.as_str());
    }
    for function in Function::ALL {
        assert_eq!(Function::parse(function.as_str()), Some(function));
        assert_eq!(serde_json::to_value(function).unwrap(), function.as_str());
    }
    let images: Vec<_> = Provider::ALL.into_iter().filter(|p| p.images()).collect();
    assert_eq!(images, [Provider::OpenAi, Provider::Google]);
    let image: Vec<_> = Function::ALL.into_iter().filter(|f| f.image()).collect();
    assert_eq!(image, [Function::CoverImage]);
}

#[tokio::test]
async fn the_costs_are_accepted_once_with_who_and_when_and_can_be_taken_back() {
    let (_dir, db) = temp_db().await;
    let id = admin(&db).await;
    assert!(!accepted(&db, Provider::OpenAi).await.unwrap());
    accept(&db, Provider::OpenAi, id, 100).await.unwrap();
    // A second tick keeps the first.
    accept(&db, Provider::OpenAi, id, 200).await.unwrap();
    assert!(accepted(&db, Provider::OpenAi).await.unwrap());
    assert!(!accepted(&db, Provider::Google).await.unwrap());
    let all = acks(&db).await.unwrap();
    assert_eq!(all.len(), 1);
    assert_eq!(all[0].provider, Provider::OpenAi);
    assert_eq!(all[0].user_id, Some(id));
    assert_eq!(all[0].username.as_deref(), Some("admin"));
    assert_eq!(all[0].at, 100);
    revoke(&db, Provider::OpenAi).await.unwrap();
    assert!(!accepted(&db, Provider::OpenAi).await.unwrap());
}

#[tokio::test]
async fn the_acceptance_stays_when_its_admin_is_deleted() {
    let (_dir, db) = temp_db().await;
    let id = admin(&db).await;
    accept(&db, Provider::Anthropic, id, 100).await.unwrap();
    sqlx::query("DELETE FROM users WHERE id = ?")
        .bind(id)
        .execute(db.write())
        .await
        .unwrap();
    let all = acks(&db).await.unwrap();
    assert_eq!((all[0].user_id, all[0].username.clone()), (None, None));
}

#[tokio::test]
async fn each_function_has_one_provider_and_model() {
    let (_dir, db) = temp_db().await;
    assert_eq!(assignment(&db, Function::TrackMatch).await.unwrap(), None);
    assign(&db, Function::TrackMatch, Provider::OpenAi, "gpt-4.1-mini")
        .await
        .unwrap();
    assign(&db, Function::TrackMatch, Provider::Anthropic, "claude-x")
        .await
        .unwrap();
    assign(&db, Function::CoverImage, Provider::Google, "imagen")
        .await
        .unwrap();
    let expected = Assignment {
        function: Function::TrackMatch,
        provider: Provider::Anthropic,
        model: "claude-x".to_owned(),
    };
    assert_eq!(
        assignment(&db, Function::TrackMatch).await.unwrap(),
        Some(expected)
    );
    assert_eq!(assignments(&db).await.unwrap().len(), 2);
    unassign(&db, Function::TrackMatch).await.unwrap();
    assert_eq!(assignment(&db, Function::TrackMatch).await.unwrap(), None);
    // The database refuses an empty model.
    assert!(
        assign(&db, Function::CoverPrompt, Provider::Xai, "")
            .await
            .is_err()
    );
}
