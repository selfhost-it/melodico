//! Two devices on one book: what a page sends late, after another device has moved on.
use axum::Router;
use serde_json::{Value, json};

use crate::{
    common::TestApp,
    fixture::{api, get, save, start},
    subsonic::{call, key},
};

const BOOK: &str = "/api/audiobooks/3";
const MINUTE: i64 = 60_000;

/// A book of an hour: one file, six chapters of ten minutes.
async fn add_hour(app: &TestApp) {
    sqlx::raw_sql(
        "INSERT INTO audiobooks(id,folder_path,title,kind,duration_ms)
         VALUES (3,'Hour','Hour','m4b',3600000);
         INSERT INTO audiobook_files(id,book_id,path,ord,duration_ms,fingerprint)
         VALUES (5,3,'Hour/Hour.m4b',0,3600000,'e');
         WITH RECURSIVE n(i) AS (SELECT 0 UNION ALL SELECT i+1 FROM n WHERE i<5)
         INSERT INTO audiobook_chapters(book_id,idx,title,start_ms,end_ms,file_id,file_offset_ms)
         SELECT 3,i,'Chapter '||(i+1),i*600000,(i+1)*600000,5,i*600000 FROM n;",
    )
    .execute(app.db.write())
    .await
    .unwrap();
}

/// A page of the web app: it numbers its saves and tells the ones nobody asked for.
struct Page<'a> {
    router: &'a Router,
    cookie: &'a str,
    id: i64,
}

impl Page<'_> {
    /// The server answers 200 with the progress, or 204 to a save it ignores.
    async fn save(&self, sequence: i64, automatic: bool, minute: i64, status: u16) -> Value {
        let order = json!({"client_id": self.id, "sequence": sequence, "automatic": automatic});
        let body = json!({"position_ms": minute * MINUTE, "order": order});
        let url = format!("{BOOK}/progress");
        api(self.router, self.cookie, "PUT", &url, body, status).await
    }

    /// Minute, chapter and completion, as this user finds them when the book opens.
    async fn place(&self) -> (i64, i64, bool) {
        let progress = &get(self.router, self.cookie, BOOK).await["book"]["progress"];
        (
            progress["position_ms"].as_i64().unwrap() / MINUTE,
            progress["chapter_idx"].as_i64().unwrap(),
            progress["finished"].as_bool().unwrap(),
        )
    }
}

#[tokio::test]
async fn the_last_device_where_the_user_pressed_play_keeps_the_book() {
    let (app, router, ada) = start().await;
    add_hour(&app).await;
    let [laptop, phone] = [42, 43].map(|id| Page {
        router: &router,
        cookie: &ada,
        id,
    });
    laptop.save(1, false, 20, 200).await;
    phone.save(1, false, 50, 200).await;
    // Delivered late, or sent by a page that wakes up: the phone keeps its place.
    laptop.save(2, true, 20, 204).await;
    assert_eq!(laptop.place().await, (50, 5, false));
    phone.save(2, true, 60, 200).await;
    laptop.save(3, true, 20, 204).await;
    assert_eq!(laptop.place().await, (60, 5, true));
    // Play there counts again, also further back. Now the phone is the one left behind.
    laptop.save(4, false, 20, 200).await;
    phone.save(3, true, 60, 204).await;
    assert_eq!(phone.place().await, (20, 2, false));
    laptop.save(5, true, 21, 200).await;
    assert_eq!(phone.place().await, (21, 2, false));
    app.stop().await;
}

#[tokio::test]
async fn a_reset_an_app_and_a_client_without_order_count_as_another_device() {
    let (app, router, ada) = start().await;
    add_hour(&app).await;
    let reader = key(&router, &ada).await;
    let laptop = Page {
        router: &router,
        cookie: &ada,
        id: 42,
    };
    // Deleting a bookmark that is not there changes nothing.
    call(&router, &reader, "deleteBookmark", "id=bf-5").await;
    laptop.save(1, true, 10, 200).await;

    save(&router, &ada, 3, 50 * MINUTE).await;
    laptop.save(2, true, 11, 204).await;
    assert_eq!(laptop.place().await, (50, 5, false));

    laptop.save(3, false, 10, 200).await;
    let half = "id=bf-5&position=1800000";
    call(&router, &reader, "createBookmark", half).await;
    laptop.save(4, true, 11, 204).await;
    assert_eq!(laptop.place().await, (30, 3, false));

    laptop.save(5, false, 10, 200).await;
    let progress = format!("{BOOK}/progress");
    api(&router, &ada, "DELETE", &progress, Value::Null, 204).await;
    laptop.save(6, true, 11, 204).await;
    assert!(get(&router, &ada, BOOK).await["book"]["progress"].is_null());
    laptop.save(7, false, 0, 200).await;
    assert_eq!(laptop.place().await, (0, 0, false));
    app.stop().await;
}

#[tokio::test]
async fn saves_of_one_page_keep_their_order_and_users_and_books_never_meet() {
    let (app, router, ada) = start().await;
    add_hour(&app).await;
    let (id, _) = app.user("mia", "user").await;
    let mia = app.cookie(id, None, None).await;
    // Two users whose pages drew the same number.
    let [ada, mia] = [&ada, &mia].map(|cookie| Page {
        router: &router,
        cookie,
        id: 42,
    });
    ada.save(2, true, 60, 200).await;
    ada.save(1, true, 20, 200).await;
    assert_eq!(ada.place().await, (60, 5, true));
    mia.save(1, true, 30, 200).await;
    assert_eq!(mia.place().await, (30, 3, false));
    assert_eq!(ada.place().await, (60, 5, true));
    // Another device of Ada, and another book of Mia, leave this one to her page.
    Page { id: 43, ..ada }.save(1, false, 60, 200).await;
    save(&router, mia.cookie, 1, 5000).await;
    mia.save(2, true, 31, 200).await;
    // Two choices at once leave one of the two places whole, never a mix.
    let phone = Page { id: 43, ..mia };
    tokio::join!(mia.save(3, false, 10, 200), phone.save(1, false, 60, 200));
    assert!([(10, 1, false), (60, 5, true)].contains(&mia.place().await));
    assert_eq!(ada.place().await, (60, 5, true));
    app.stop().await;
}
