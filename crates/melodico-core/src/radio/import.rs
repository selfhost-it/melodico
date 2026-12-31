//! An update of the catalog: the stations go into a new table, `radio_stations_new`, which then
//! replaces `radio_stations` in one transaction. Until then readers see the old catalog whole.
//!
//! The statements use `sqlx::query`: the macros cannot check a table that the migrations do not
//! create.

use super::{Station, place};
use crate::db::Db;
use tokio_util::sync::CancellationToken;

/// The table of `radio_stations` in the migration 0005, under the name of the new table. A test
/// checks that both have the same columns.
const CREATE: &str = "CREATE TABLE radio_stations_new (
    uuid         TEXT PRIMARY KEY NOT NULL,
    name         TEXT NOT NULL,
    url          TEXT NOT NULL,
    url_resolved TEXT NOT NULL,
    homepage     TEXT NOT NULL,
    favicon      TEXT NOT NULL,
    countrycode  TEXT NOT NULL,
    country      TEXT NOT NULL,
    state        TEXT NOT NULL,
    language     TEXT NOT NULL,
    tags         TEXT NOT NULL,
    codec        TEXT NOT NULL,
    bitrate      INTEGER NOT NULL,
    geo_lat      REAL,
    geo_long     REAL,
    votes        INTEGER NOT NULL,
    clickcount   INTEGER NOT NULL,
    lastcheckok  INTEGER NOT NULL,
    place        TEXT
) STRICT";

/// A station listed twice keeps its first row.
const INSERT: &str = "INSERT OR IGNORE INTO radio_stations_new
    (uuid, name, url, url_resolved, homepage, favicon, countrycode, country, state, language, tags, codec, bitrate, geo_lat, geo_long, votes, clickcount, lastcheckok, place)
    VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)";

/// A station with coordinates and no place takes the most common place of the stations of its
/// country in the same cell of 1 degree of latitude and longitude.
const PLACES_BY_COORDINATES: &str = "
WITH counted AS (
    SELECT countrycode, round(geo_lat) AS lat, round(geo_long) AS long, place, count(*) AS n
    FROM radio_stations_new
    WHERE place IS NOT NULL AND geo_lat IS NOT NULL AND geo_long IS NOT NULL
    GROUP BY countrycode, lat, long, place
), best AS (
    SELECT countrycode, lat, long, place,
           row_number() OVER (PARTITION BY countrycode, lat, long ORDER BY n DESC, place) AS rank
    FROM counted
)
UPDATE radio_stations_new AS s SET place = best.place
FROM best
WHERE best.rank = 1 AND s.place IS NULL AND s.geo_lat IS NOT NULL AND s.geo_long IS NOT NULL
  AND best.countrycode = s.countrycode AND best.lat = round(s.geo_lat)
  AND best.long = round(s.geo_long)";

/// Where each place stands on the map, from the stations of `radio_stations`: a place, or a country
/// alone (`place` NULL, among all the stations of the country), at the mean of its stations in the
/// cell of 1 degree of latitude and longitude that holds most of them, so a few stations far away do
/// not move it out of its country. Done once per update, so the map reads it without a scan.
pub(super) const PLACE_COORDINATES: &str = "
DELETE FROM radio_places;
WITH cells AS (
    SELECT countrycode, place, count(*) AS n, round(geo_lat) AS y, round(geo_long) AS x,
           avg(geo_lat) AS lat, avg(geo_long) AS long
    FROM radio_stations
    WHERE place IS NOT NULL AND geo_lat IS NOT NULL AND geo_long IS NOT NULL
    GROUP BY countrycode, place, y, x
    UNION ALL
    SELECT countrycode, NULL, count(*), round(geo_lat) AS y, round(geo_long) AS x,
           avg(geo_lat), avg(geo_long)
    FROM radio_stations
    WHERE geo_lat IS NOT NULL AND geo_long IS NOT NULL
    GROUP BY countrycode, y, x
), best AS (
    SELECT countrycode, place, lat, long,
           row_number() OVER (PARTITION BY countrycode, place ORDER BY n DESC, y, x) AS rank
    FROM cells
)
INSERT INTO radio_places (countrycode, place, lat, long)
SELECT countrycode, place, lat, long FROM best WHERE rank = 1";

/// An update of the catalog in progress.
pub struct Import {
    db: Db,
    stations: u64,
    skipped: u64,
}

impl Import {
    /// Starts an update: an empty `radio_stations_new`, in place of any that an interrupted
    /// update left.
    pub async fn begin(db: &Db) -> Result<Self, String> {
        sqlx::query("DROP TABLE IF EXISTS radio_stations_new")
            .execute(db.write())
            .await
            .map_err(failed)?;
        sqlx::query(CREATE)
            .execute(db.write())
            .await
            .map_err(failed)?;
        Ok(Self {
            db: db.clone(),
            stations: 0,
            skipped: 0,
        })
    }

    /// Adds `stations` in one transaction. HLS streams, stations whose last check failed and
    /// stations without an id or a URL are skipped.
    pub async fn add(&mut self, stations: &[Station]) -> Result<(), String> {
        let mut tx = self.db.begin_write().await.map_err(failed)?;
        for station in stations {
            if station.hls != 0
                || station.lastcheckok == 0
                || station.uuid.is_empty()
                || (station.url.is_empty() && station.url_resolved.is_empty())
            {
                crate::metrics::metrics().catalog_entry(if station.hls != 0 {
                    "unsupported"
                } else {
                    "invalid"
                });
                self.skipped += 1;
                continue;
            }
            // Coordinates out of range count as none.
            let (lat, long) = match (station.geo_lat, station.geo_long) {
                (Some(lat), Some(long))
                    if (-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&long) =>
                {
                    (Some(lat), Some(long))
                }
                _ => (None, None),
            };
            let added = sqlx::query(INSERT)
                .bind(&station.uuid)
                .bind(station.name.trim())
                .bind(&station.url)
                .bind(&station.url_resolved)
                .bind(&station.homepage)
                .bind(&station.favicon)
                .bind(station.countrycode.trim().to_ascii_uppercase())
                .bind(station.country.trim())
                .bind(&station.state)
                .bind(&station.language)
                .bind(&station.tags)
                .bind(&station.codec)
                .bind(station.bitrate)
                .bind(lat)
                .bind(long)
                .bind(station.votes)
                .bind(station.clickcount)
                .bind(station.lastcheckok)
                .bind(place(&station.state, &station.country))
                .execute(&mut *tx)
                .await
                .map_err(failed)?;
            crate::metrics::metrics().catalog_entry(if added.rows_affected() == 0 {
                "duplicate"
            } else {
                "accepted"
            });
            self.stations += added.rows_affected();
        }
        tx.commit().await.map_err(failed)
    }

    /// The stations added so far.
    pub fn stations(&self) -> u64 {
        self.stations
    }

    /// The stations skipped so far: HLS, failed check, no id or URL.
    pub fn skipped(&self) -> u64 {
        self.skipped
    }

    /// Ends the update: places from coordinates, then the new table replaces `radio_stations`
    /// and the coordinates of the places are worked out again, in one transaction. Returns the number of stations. On an error the new table is dropped:
    /// the catalog stays as it was.
    pub async fn finish(self) -> Result<u64, String> {
        self.finish_with(&CancellationToken::new(), async { Ok(()) })
            .await
    }

    /// The archive is installed after preparing coordinates and before commit.
    /// The caller can restore the old file if cancellation or commit fails.
    pub async fn finish_with(
        self,
        stop: &CancellationToken,
        publish: impl Future<Output = Result<(), String>>,
    ) -> Result<u64, String> {
        match self.swap(stop, publish).await {
            Ok(()) => {
                crate::metrics::metrics().catalog_stations(self.stations);
                Ok(self.stations)
            }
            Err(e) => {
                self.abort().await;
                Err(e)
            }
        }
    }

    async fn swap(
        &self,
        stop: &CancellationToken,
        publish: impl Future<Output = Result<(), String>>,
    ) -> Result<(), String> {
        sqlx::query(PLACES_BY_COORDINATES)
            .execute(self.db.write())
            .await
            .map_err(failed)?;
        let mut tx = self.db.begin_write().await.map_err(failed)?;
        if stop.is_cancelled() {
            return Err("cancelled".to_owned());
        }
        for statement in [
            "DROP TABLE radio_stations",
            "ALTER TABLE radio_stations_new RENAME TO radio_stations",
            "CREATE INDEX radio_stations_place ON radio_stations (countrycode, place)",
        ] {
            sqlx::query(statement)
                .execute(&mut *tx)
                .await
                .map_err(failed)?;
        }
        sqlx::raw_sql(PLACE_COORDINATES)
            .execute(&mut *tx)
            .await
            .map_err(failed)?;
        if stop.is_cancelled() {
            return Err("cancelled".to_owned());
        }
        publish.await?;
        if stop.is_cancelled() {
            return Err("cancelled".to_owned());
        }
        tx.commit().await.map_err(failed)
    }

    /// Drops the new table: the catalog stays as it was.
    pub async fn abort(self) {
        let dropped = sqlx::query("DROP TABLE IF EXISTS radio_stations_new")
            .execute(self.db.write())
            .await;
        if let Err(e) = dropped {
            tracing::warn!(error = %e, "cannot drop the unfinished radio catalog");
        }
    }
}

fn failed(e: impl std::fmt::Display) -> String {
    format!("radio catalog: {e}")
}

#[cfg(test)]
mod tests;
