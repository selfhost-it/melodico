//! What each method of the Subsonic API requires of the user of the app: every method of
//! `/rest`, without credentials and for each role, without the permission `app_access`, without
//! a library, and with overrides that turn the defaults of the role around.
//! See docs/subsonic.md.

mod common;

use common::TestApp;
use common::library::load;
use melodico_core::access::{Permission, Role};
use serde_json::Value;

/// What a method needs, besides a key of a user with `app_access`.
#[derive(Clone, Copy, Debug)]
enum Need {
    /// Nothing, not even a key.
    Public,
    /// The key only.
    Key,
    /// The Music library.
    Music,
    Books,
    /// The Music library and a contributor (not a listener).
    Contributor,
    /// The Music library and `download_originals`.
    Download,
    /// `start_scan`.
    Scan,
    /// The Radio library.
    Radio,
    /// Refused to everyone: the stations are managed in the web app.
    Never,
}

/// Every method melodico answers, with parameters that reach the check of its rights, and what it
/// needs. A song, album or artist is one of `common::library`.
const METHODS: &[(&str, &str, Need)] = &[
    ("getOpenSubsonicExtensions", "", Need::Public),
    ("ping", "", Need::Key),
    ("getLicense", "", Need::Key),
    ("getUser", "username={me}", Need::Key),
    ("getMusicFolders", "", Need::Key),
    ("getBookmarks", "", Need::Books),
    ("createBookmark", "id=bf-1&position=0", Need::Books),
    ("deleteBookmark", "id=bf-1", Need::Books),
    ("getIndexes", "musicFolderId=2", Need::Books),
    ("stream", "id=bf-1", Need::Books),
    ("getCoverArt", "id=ab-1", Need::Books),
    ("getScanStatus", "", Need::Key),
    ("hls.m3u8", "id=tr-1", Need::Key),
    ("getAvatar", "username={me}", Need::Key),
    ("noSuchMethod", "", Need::Key),
    ("startScan", "", Need::Scan),
    ("getInternetRadioStations", "", Need::Radio),
    (
        "createInternetRadioStation",
        "name=R&streamUrl=http://r.example/",
        Need::Never,
    ),
    ("updateInternetRadioStation", "id=1&name=R", Need::Never),
    ("deleteInternetRadioStation", "id=1", Need::Never),
    ("stream", "id=tr-1", Need::Music),
    ("getCoverArt", "id=al-1", Need::Music),
    ("download", "id=tr-1", Need::Download),
    ("getIndexes", "", Need::Music),
    ("getArtists", "", Need::Music),
    ("getArtist", "id=ar-1", Need::Music),
    ("getMusicDirectory", "id=al-1", Need::Music),
    ("getGenres", "", Need::Music),
    ("getAlbum", "id=al-1", Need::Music),
    ("getSong", "id=tr-1", Need::Music),
    ("getAlbumList", "type=newest", Need::Music),
    ("getAlbumList2", "type=newest", Need::Music),
    ("getRandomSongs", "", Need::Music),
    ("getSongsByGenre", "genre=Jazz", Need::Music),
    ("getStarred", "", Need::Music),
    ("getStarred2", "", Need::Music),
    ("getTopSongs", "artist=Miles%20Davis", Need::Music),
    ("getSimilarSongs", "id=tr-1", Need::Music),
    ("getSimilarSongs2", "id=tr-1", Need::Music),
    ("getArtistInfo", "id=ar-1", Need::Music),
    ("getArtistInfo2", "id=ar-1", Need::Music),
    ("getAlbumInfo", "id=al-1", Need::Music),
    ("getAlbumInfo2", "id=al-1", Need::Music),
    ("search2", "query=blue", Need::Music),
    ("search3", "query=blue", Need::Music),
    ("getPlaylists", "", Need::Music),
    ("getPlaylist", "id=pl-999", Need::Music),
    ("getNowPlaying", "", Need::Music),
    ("getPlayQueue", "", Need::Music),
    ("getPlayQueueByIndex", "", Need::Music),
    ("savePlayQueue", "id=tr-1&current=tr-1", Need::Music),
    (
        "savePlayQueueByIndex",
        "id=tr-1&currentIndex=0",
        Need::Music,
    ),
    ("scrobble", "id=tr-1&submission=false", Need::Music),
    ("createPlaylist", "name=Mia&songId=tr-1", Need::Contributor),
    (
        "updatePlaylist",
        "playlistId=pl-999&name=Mia",
        Need::Contributor,
    ),
    ("deletePlaylist", "id=pl-999", Need::Contributor),
    ("star", "id=tr-1", Need::Contributor),
    ("unstar", "id=tr-1", Need::Contributor),
    ("setRating", "id=tr-1&rating=3", Need::Contributor),
];

/// The error code of `method` with `params` and `credentials`; None when it passes, or when the
/// answer is a file.
async fn error_of(app: &TestApp, method: &str, params: &str, credentials: &str) -> Option<i64> {
    let path = format!("/rest/{method}?v=1.16.1&c=Matrice&f=json&{params}&{credentials}");
    let response = app.get(&path).await;
    assert_eq!(response.status(), 200, "{method}");
    let json = response
        .headers()
        .get("content-type")
        .is_some_and(|kind| kind.to_str().unwrap().starts_with("application/json"));
    if !json {
        return None;
    }
    let body: Value = response.json().await.unwrap();
    let body = &body["subsonic-response"];
    match body["status"].as_str() {
        Some("ok") => None,
        _ => Some(body["error"]["code"].as_i64().unwrap()),
    }
}

/// What the test changes in the rights of a user of the matrix.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Change {
    Nothing,
    /// The override `app_access` false.
    NoApps,
    NoMusic,
    NoBooks,
    NoRadio,
    /// Overrides that turn around the defaults of `start_scan` and `download_originals`.
    Flipped,
}

/// A user of the matrix: its role, and what the test changed in its rights.
#[derive(Clone, Copy, Debug)]
struct Case {
    role: Role,
    change: Change,
}

impl Case {
    fn has(self, permission: Permission) -> bool {
        let default = self.role.defaults().contains(permission);
        // An admin has every permission: its overrides count for nothing.
        self.role == Role::Admin || (default != (self.change == Change::Flipped))
    }

    /// True when `need` refuses this user with error 50.
    fn refused(self, need: Need) -> bool {
        if self.change == Change::NoApps && self.role != Role::Admin {
            return !matches!(need, Need::Public);
        }
        let music = self.change != Change::NoMusic;
        match need {
            Need::Public | Need::Key => false,
            Need::Never => true,
            Need::Music => !music,
            Need::Books => self.change == Change::NoBooks,
            Need::Contributor => !music || self.role == Role::Listener,
            Need::Download => !music || !self.has(Permission::DownloadOriginals),
            Need::Scan => !self.has(Permission::StartScan),
            Need::Radio => self.change == Change::NoRadio,
        }
    }

    /// The overrides and libraries of the case, as columns of `users`.
    fn columns(self) -> String {
        let flip =
            |p: Permission| format!(r#""{}": {}"#, p.as_str(), !self.role.defaults().contains(p));
        let overrides = match self.change {
            Change::NoApps => r#""app_access": false"#.to_owned(),
            Change::Flipped => [Permission::StartScan, Permission::DownloadOriginals]
                .map(flip)
                .join(", "),
            _ => String::new(),
        };
        format!(
            "perm_overrides = '{{{overrides}}}', lib_music = {}, lib_audiobooks = {}, lib_radio = {}",
            i32::from(self.change != Change::NoMusic),
            i32::from(self.change != Change::NoBooks),
            i32::from(self.change != Change::NoRadio)
        )
    }
}

#[tokio::test]
async fn without_a_key_only_the_public_method_answers() {
    let app = TestApp::start().await;
    load(&app.db).await;
    for &(method, params, need) in METHODS {
        let expected = (!matches!(need, Need::Public)).then_some(10);
        let params = params.replace("{me}", "nessuno");
        assert_eq!(
            error_of(&app, method, &params, "").await,
            expected,
            "{method}"
        );
    }
    // A wrong key is refused before the method: a few, within the limits of the failures.
    for method in ["ping", "getAlbum", "startScan"] {
        assert_eq!(
            error_of(&app, method, "id=al-1", "apiKey=sbagliata").await,
            Some(44)
        );
    }
    app.stop().await;
}

#[tokio::test]
async fn every_method_answers_as_the_rights_of_the_user_say() {
    let app = TestApp::start().await;
    load(&app.db).await;
    let mut n = 0;
    let mut failures = Vec::new();
    for role in [Role::Admin, Role::User, Role::Listener] {
        let changes = [
            Change::Nothing,
            Change::NoApps,
            Change::NoMusic,
            Change::NoBooks,
            Change::NoRadio,
            Change::Flipped,
        ];
        for change in changes {
            let case = Case { role, change };
            n += 1;
            let username = format!("{}-{n}", role.as_str());
            let (id, client) = app.user(&username, role.as_str()).await;
            let (_, key) = app.app_key(&client).await;
            let sql = format!("UPDATE users SET {} WHERE id = ?", case.columns());
            sqlx::query(sqlx::AssertSqlSafe(sql))
                .bind(id)
                .execute(app.db.write())
                .await
                .unwrap();
            for &(method, params, need) in METHODS {
                let params = params.replace("{me}", &username);
                let code = error_of(&app, method, &params, &format!("apiKey={key}")).await;
                // Refused is error 50; any other answer went past the check of the rights.
                if (code == Some(50)) != case.refused(need) || matches!(code, Some(10 | 40 | 44)) {
                    failures.push(format!("{method}?{params} {case:?}: {code:?}"));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    app.stop().await;
}
