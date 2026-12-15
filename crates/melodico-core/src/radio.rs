//! The radio-browser catalog in SQLite: the stations of the table `radio_stations`, replaced whole
//! at each update, and the continent of each country in `radio_countries`. Then what each
//! user does with the radio: personal stations, favorites and history. One id names a
//! station: the uuid of radio-browser, or the random uuid of a personal station.

pub mod browse;
pub mod custom;
pub mod favorites;
pub mod history;
mod import;
mod place;

use serde::{Deserialize, Deserializer, Serialize};

use crate::db::Db;

pub use import::Import;
pub use place::place;

/// The stations of the catalog.
pub async fn count(db: &Db) -> Result<u64, String> {
    let stations = sqlx::query_scalar!("SELECT count(*) FROM radio_stations")
        .fetch_one(db.read())
        .await
        .map_err(|e| format!("radio catalog: {e}"))?;
    Ok(u64::try_from(stations).unwrap_or_default())
}

/// The name and the logo URL of the station `id`, if `user` can see it: a station of the catalog,
/// a personal station of the user or a published one.
pub async fn logo(db: &Db, user: i64, id: &str) -> Result<Option<(String, String)>, String> {
    let station = sqlx::query!(
        r#"SELECT name AS "name!: String", favicon AS "logo!: String"
           FROM radio_stations WHERE uuid = ?1
           UNION ALL
           SELECT name, logo FROM radio_custom_stations
           WHERE id = ?1 AND (owner_id = ?2 OR published = 1)
           LIMIT 1"#,
        id,
        user
    )
    .fetch_optional(db.read())
    .await
    .map_err(|e| format!("radio catalog: {e}"))?;
    Ok(station.map(|s| (s.name, s.logo)))
}

/// Where to play a station.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Source {
    pub url: String,
    /// The station may use the local network: a personal station of an admin.
    pub local: bool,
    /// A personal station, which radio-browser does not know.
    pub custom: bool,
}

/// How to play the station `id` for `user`: the `url_resolved` of a station of the catalog, else
/// its `url`, or the URL of a personal station the user can see. `None` for any other id.
pub async fn source(db: &Db, user: i64, id: &str) -> Result<Option<Source>, String> {
    let source = sqlx::query!(
        r#"SELECT CASE WHEN url_resolved <> '' THEN url_resolved ELSE url END AS "url!: String",
                  0 AS "local!: bool", 0 AS "custom!: bool"
           FROM radio_stations WHERE uuid = ?1
           UNION ALL
           SELECT c.url, u.role = 'admin', 1
           FROM radio_custom_stations AS c JOIN users AS u ON u.id = c.owner_id
           WHERE c.id = ?1 AND (c.owner_id = ?2 OR c.published = 1)
           LIMIT 1"#,
        id,
        user
    )
    .fetch_optional(db.read())
    .await
    .map_err(|e| format!("radio catalog: {e}"))?;
    Ok(source.map(|s| Source {
        url: s.url,
        local: s.local,
        custom: s.custom,
    }))
}

/// True once the radio catalog has stations.
pub async fn has_stations(db: &Db) -> sqlx::Result<bool> {
    sqlx::query_scalar!(r#"SELECT EXISTS (SELECT 1 FROM radio_stations) AS "found!: bool""#)
        .fetch_one(db.read())
        .await
}

/// The setting `radio.max_streams`: the streams played at once, `default` when it is missing or
/// not a positive number.
pub async fn max_streams(db: &Db, default: usize) -> usize {
    let value = sqlx::query_scalar!("SELECT value FROM settings WHERE key = 'radio.max_streams'")
        .fetch_optional(db.read())
        .await;
    match value {
        Ok(value) => value
            .and_then(|v| serde_json::from_str::<usize>(&v).ok())
            .filter(|&n| n > 0)
            .unwrap_or(default),
        Err(e) => {
            tracing::warn!(error = %e, "cannot read radio.max_streams");
            default
        }
    }
}

/// A station as the lists of the radio show it: favorites and history.
#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
#[schema(as = RadioStation)]
pub struct Summary {
    pub id: String,
    pub name: String,
    pub homepage: String,
    /// ISO 3166-1 alpha-2; empty for a personal station.
    pub countrycode: String,
    pub place: Option<String>,
    pub tags: String,
    pub codec: String,
    pub bitrate: i64,
    /// A personal station.
    pub custom: bool,
}

/// A station of radio-browser, as `/json/stations` gives it: only the fields melodico keeps. A null
/// or missing text is empty and a null or missing number is 0, so one odd station does not stop an
/// update.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct Station {
    #[serde(rename = "stationuuid", default, deserialize_with = "text")]
    pub uuid: String,
    #[serde(default, deserialize_with = "text")]
    pub name: String,
    #[serde(default, deserialize_with = "text")]
    pub url: String,
    #[serde(default, deserialize_with = "text")]
    pub url_resolved: String,
    #[serde(default, deserialize_with = "text")]
    pub homepage: String,
    #[serde(default, deserialize_with = "text")]
    pub favicon: String,
    #[serde(default, deserialize_with = "text")]
    pub countrycode: String,
    #[serde(default, deserialize_with = "text")]
    pub country: String,
    #[serde(default, deserialize_with = "text")]
    pub state: String,
    #[serde(default, deserialize_with = "text")]
    pub language: String,
    #[serde(default, deserialize_with = "text")]
    pub tags: String,
    #[serde(default, deserialize_with = "text")]
    pub codec: String,
    #[serde(default, deserialize_with = "number")]
    pub bitrate: i64,
    #[serde(default)]
    pub geo_lat: Option<f64>,
    #[serde(default)]
    pub geo_long: Option<f64>,
    #[serde(default, deserialize_with = "number")]
    pub votes: i64,
    #[serde(default, deserialize_with = "number")]
    pub clickcount: i64,
    /// 1 if the last check of radio-browser reached the stream.
    #[serde(default, deserialize_with = "number")]
    pub lastcheckok: i64,
    /// 1 for an HLS stream, which melodico does not play.
    #[serde(default, deserialize_with = "number")]
    pub hls: i64,
}

/// The stations of a page of `/json/stations`.
pub fn parse(page: &[u8]) -> Result<Vec<Station>, String> {
    serde_json::from_slice(page).map_err(|e| format!("radio-browser: invalid stations: {e}"))
}

fn text<'de, D: Deserializer<'de>>(value: D) -> Result<String, D::Error> {
    Ok(Option::<String>::deserialize(value)?.unwrap_or_default())
}

fn number<'de, D: Deserializer<'de>>(value: D) -> Result<i64, D::Error> {
    Ok(Option::<i64>::deserialize(value)?.unwrap_or_default())
}

#[cfg(test)]
mod tests;
