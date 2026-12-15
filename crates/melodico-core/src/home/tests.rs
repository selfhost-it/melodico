use jiff::Timestamp;

use super::*;
use crate::db::testing::{LIBRARY, temp_db};

fn ts(text: &str) -> i64 {
    text.parse::<Timestamp>().expect("a timestamp").as_second()
}

#[tokio::test]
async fn the_home_gathers_every_part_for_the_user() {
    let (_dir, db) = temp_db().await;
    sqlx::raw_sql(LIBRARY).execute(db.write()).await.unwrap();
    sqlx::raw_sql(
        "INSERT INTO users (id, username, display_name) VALUES (1, 'anna', 'Anna'), (2, 'bruno', 'Bruno');
         UPDATE albums SET track_count = 2;
         INSERT INTO playlists (id, owner_id, name, updated_at) VALUES
             (1, 1, 'Domenica lenta', 10), (2, 2, 'Di Bruno', 20), (3, 1, 'In macchina', 30);
         UPDATE playlists SET shared = 1 WHERE id = 2;
         INSERT INTO play_queue (user_id, track_ids, current_index, position_ms, updated_at, changed_by)
             VALUES (1, '[1,2]', 0, 0, 0, 'Melodico web');",
    )
    .execute(db.write())
    .await
    .unwrap();
    let played = ts("2026-12-08T20:00:00Z");
    sqlx::query("INSERT INTO plays (user_id, track_id, played_at, listened_ms, source) VALUES (1, 1, ?, 60000, 'web')")
        .bind(played)
        .execute(db.write())
        .await
        .unwrap();
    let clock = Clock::new("Europe/Rome", ts("2026-12-10T12:00:00Z")).unwrap();
    let all = Sections {
        music: true,
        radio: true,
    };
    let home = home(&db, 1, &clock, all).await.unwrap();
    assert_eq!(home.rhythm.heatmap[1][21], 1);
    assert_eq!(home.week.listened_ms, 60_000);
    assert_eq!(home.artist_of_month.map(|a| a.id), Some(1));
    assert_eq!(
        home.album_of_month.map(|a| (a.album.id, a.plays)),
        Some((1, 1))
    );
    let resume = home.resume.unwrap();
    assert_eq!(
        (resume.album.title.as_str(), resume.track_number),
        ("Album", 1)
    );
    assert_eq!(home.last_radio, None);
    assert_eq!(
        home.recently_added.iter().map(|a| a.id).collect::<Vec<_>>(),
        [1]
    );
    let names: Vec<&str> = home.playlists.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(
        names,
        ["In macchina", "Domenica lenta"],
        "the user's own, the last changed first"
    );
    let radio = Sections {
        music: false,
        radio: true,
    };
    let home = super::home(&db, 1, &clock, radio).await.unwrap();
    assert_eq!(
        home,
        Home::default(),
        "nothing of the music without its library"
    );
}
