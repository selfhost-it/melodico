//! Personal stations: added by hand, from a URL or an M3U or PLS file, and visible to
//! their owner only until an admin publishes them. The owner changes and deletes them.

use serde::Serialize;
use url::Url;

use crate::db::Db;

/// The longest name of a station, in characters.
pub const MAX_NAME: usize = 200;
/// The longest URL kept.
pub const MAX_URL: usize = 2048;

/// A personal station.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct CustomStation {
    pub id: String,
    pub owner_id: i64,
    pub name: String,
    pub url: String,
    pub homepage: String,
    /// The URL of the logo; empty for none.
    pub logo: String,
    pub published: bool,
    /// Unix seconds.
    pub created_at: i64,
}

/// What the owner gives of a station.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Fields {
    pub name: String,
    pub url: String,
    pub homepage: String,
    pub logo: String,
}

impl Fields {
    /// The fields trimmed, or why they cannot be kept: a name of 1 to [`MAX_NAME`] characters, an
    /// `http` or `https` URL, and a homepage and a logo that are empty or such URLs. Other
    /// schemes (`javascript:`, `file:`) never reach a page or the server.
    pub fn checked(&self) -> Result<Fields, String> {
        let name = self.name.trim();
        if name.is_empty() || name.chars().count() > MAX_NAME {
            return Err(format!("the name needs 1 to {MAX_NAME} characters"));
        }
        let fields = Fields {
            name: name.to_owned(),
            url: self.url.trim().to_owned(),
            homepage: self.homepage.trim().to_owned(),
            logo: self.logo.trim().to_owned(),
        };
        web_url("url", &fields.url)?;
        for (what, value) in [("homepage", &fields.homepage), ("logo", &fields.logo)] {
            if !value.is_empty() {
                web_url(what, value)?;
            }
        }
        Ok(fields)
    }
}

/// Ok for an absolute `http` or `https` URL of at most [`MAX_URL`] bytes.
fn web_url(what: &str, value: &str) -> Result<(), String> {
    let url = Url::parse(value).map_err(|_| format!("{what}: not a valid URL"))?;
    if !matches!(url.scheme(), "http" | "https") || value.len() > MAX_URL {
        return Err(format!(
            "{what}: an http or https URL of at most {MAX_URL} bytes"
        ));
    }
    Ok(())
}

/// A new random id: a uuid of version 4, as those of radio-browser look.
fn new_id() -> String {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).expect("random numbers from the system");
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let hex = hex::encode(bytes);
    format!(
        "{}-{}-{}-{}-{}",
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..]
    )
}

/// Adds the station `fields` (checked) of `owner`, private.
pub async fn create(db: &Db, owner: i64, fields: &Fields) -> Result<CustomStation, String> {
    let id = new_id();
    sqlx::query!(
        "INSERT INTO radio_custom_stations (id, owner_id, name, url, homepage, logo)
         VALUES (?, ?, ?, ?, ?, ?)",
        id,
        owner,
        fields.name,
        fields.url,
        fields.homepage,
        fields.logo
    )
    .execute(db.write())
    .await
    .map_err(|e| format!("radio stations: {e}"))?;
    get(db, owner, &id)
        .await?
        .ok_or_else(|| "radio stations: the new station is gone".to_owned())
}

/// Changes the station `id` of `owner` to `fields` (checked) and makes it private again: the admin
/// publishes only what they checked. False if `owner` has no such station.
pub async fn update(db: &Db, owner: i64, id: &str, fields: &Fields) -> Result<bool, String> {
    let done = sqlx::query!(
        "UPDATE radio_custom_stations SET name = ?, url = ?, homepage = ?, logo = ?, published = 0
         WHERE id = ? AND owner_id = ?",
        fields.name,
        fields.url,
        fields.homepage,
        fields.logo,
        id,
        owner
    )
    .execute(db.write())
    .await
    .map_err(|e| format!("radio stations: {e}"))?;
    Ok(done.rows_affected() == 1)
}

/// Deletes the station `id` of `owner`, with the favorites and the history that name it. False if
/// `owner` has no such station.
pub async fn delete(db: &Db, owner: i64, id: &str) -> Result<bool, String> {
    let done = sqlx::query!(
        "DELETE FROM radio_custom_stations WHERE id = ? AND owner_id = ?",
        id,
        owner
    )
    .execute(db.write())
    .await
    .map_err(|e| format!("radio stations: {e}"))?;
    Ok(done.rows_affected() == 1)
}

/// Makes the station `id` visible to every user, or to its owner only. False if there is no such
/// station.
pub async fn publish(db: &Db, id: &str, published: bool) -> Result<bool, String> {
    let done = sqlx::query!(
        "UPDATE radio_custom_stations SET published = ? WHERE id = ?",
        published,
        id
    )
    .execute(db.write())
    .await
    .map_err(|e| format!("radio stations: {e}"))?;
    Ok(done.rows_affected() == 1)
}

/// The station `id`, if `user` can see it: its own or a published one.
pub async fn get(db: &Db, user: i64, id: &str) -> Result<Option<CustomStation>, String> {
    sqlx::query_as!(
        CustomStation,
        r#"SELECT id, owner_id, name, url, homepage, logo, published AS "published: bool",
                  created_at
           FROM radio_custom_stations WHERE id = ? AND (owner_id = ? OR published = 1)"#,
        id,
        user
    )
    .fetch_optional(db.read())
    .await
    .map_err(|e| format!("radio stations: {e}"))
}

/// The stations `user` can see, by name: its own and the published ones.
pub async fn visible(db: &Db, user: i64) -> Result<Vec<CustomStation>, String> {
    sqlx::query_as!(
        CustomStation,
        r#"SELECT id, owner_id, name, url, homepage, logo, published AS "published: bool",
                  created_at
           FROM radio_custom_stations WHERE owner_id = ? OR published = 1
           ORDER BY name COLLATE NOCASE, id"#,
        user
    )
    .fetch_all(db.read())
    .await
    .map_err(|e| format!("radio stations: {e}"))
}

/// Every personal station, by name: for the admin, who publishes them.
pub async fn all(db: &Db) -> Result<Vec<CustomStation>, String> {
    sqlx::query_as!(
        CustomStation,
        r#"SELECT id, owner_id, name, url, homepage, logo, published AS "published: bool",
                  created_at
           FROM radio_custom_stations ORDER BY name COLLATE NOCASE, id"#
    )
    .fetch_all(db.read())
    .await
    .map_err(|e| format!("radio stations: {e}"))
}

#[cfg(test)]
mod tests;
