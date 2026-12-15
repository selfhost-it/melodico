//! What the radio page shows of the catalog: the stations by continent, the places
//! on the map with their stations, the search of a place or a station, and a station never heard
//! ("Sorprendimi").

use serde::Serialize;

use super::Summary;
use crate::db::Db;

/// The catalog at a glance: its stations, its countries and the stations of each continent.
#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
#[schema(as = RadioOverview)]
pub struct Overview {
    pub stations: i64,
    pub countries: i64,
    /// The continents with stations, the most first.
    pub continents: Vec<Continent>,
}

#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
#[schema(as = RadioContinent)]
pub struct Continent {
    /// `AF`, `AN`, `AS`, `EU`, `NA`, `OC` or `SA`.
    pub code: String,
    pub stations: i64,
}

/// A place on the map: a city or region of a country, or the country itself (`place` null) for
/// its stations without one.
#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
#[schema(as = RadioPlace)]
pub struct Place {
    pub continent: String,
    /// ISO 3166-1 alpha-2.
    pub countrycode: String,
    pub place: Option<String>,
    /// The mean of the coordinates of its stations; none when no station has them.
    pub lat: Option<f64>,
    pub long: Option<f64>,
    pub stations: i64,
}

/// Which stations to list. `place`: `Some("")` is the stations of the country without a place.
#[derive(Clone, Debug, Default)]
pub struct Filter<'a> {
    pub continent: Option<&'a str>,
    pub country: Option<&'a str>,
    pub place: Option<&'a str>,
    /// Part of the name, in any case.
    pub name: Option<&'a str>,
    /// Only the stations the user never started.
    pub fresh: bool,
}

/// A station never heard, and its continent, for the map.
#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
#[schema(as = RadioSurprise)]
pub struct Surprise {
    pub station: Summary,
    pub continent: Option<String>,
}

fn failed(e: &sqlx::Error) -> String {
    format!("radio catalog: {e}")
}

/// The stations and countries of the catalog, and the stations of each continent.
pub async fn overview(db: &Db) -> Result<Overview, String> {
    let totals = sqlx::query!(
        r#"SELECT count(*) AS "stations!: i64",
                  count(DISTINCT NULLIF(countrycode, '')) AS "countries!: i64"
           FROM radio_stations"#
    )
    .fetch_one(db.read())
    .await
    .map_err(|e| failed(&e))?;
    let continents = sqlx::query_as!(
        Continent,
        r#"SELECT c.continent AS "code!: String", count(*) AS "stations!: i64"
           FROM radio_stations AS s JOIN radio_countries AS c ON c.countrycode = s.countrycode
           GROUP BY c.continent ORDER BY 2 DESC, 1"#
    )
    .fetch_all(db.read())
    .await
    .map_err(|e| failed(&e))?;
    Ok(Overview {
        stations: totals.stations,
        countries: totals.countries,
        continents,
    })
}

/// The `limit` places of `continent` with the most stations.
pub async fn places(db: &Db, continent: &str, limit: i64) -> Result<Vec<Place>, String> {
    sqlx::query_as!(
        Place,
        r#"SELECT c.continent AS "continent!: String", s.countrycode AS "countrycode!: String",
                  s.place AS "place?: String", avg(s.geo_lat) AS "lat?: f64",
                  avg(s.geo_long) AS "long?: f64", count(*) AS "stations!: i64"
           FROM radio_stations AS s JOIN radio_countries AS c ON c.countrycode = s.countrycode
           WHERE c.continent = ?1
           GROUP BY s.countrycode, s.place
           ORDER BY 6 DESC, s.place IS NULL, s.place LIMIT ?2"#,
        continent,
        limit
    )
    .fetch_all(db.read())
    .await
    .map_err(|e| failed(&e))
}

/// The `limit` places whose name, or whose country's English name, holds `text`, in any case.
pub async fn find_places(db: &Db, text: &str, limit: i64) -> Result<Vec<Place>, String> {
    sqlx::query_as!(
        Place,
        r#"SELECT c.continent AS "continent!: String", s.countrycode AS "countrycode!: String",
                  s.place AS "place?: String", avg(s.geo_lat) AS "lat?: f64",
                  avg(s.geo_long) AS "long?: f64", count(*) AS "stations!: i64"
           FROM radio_stations AS s JOIN radio_countries AS c ON c.countrycode = s.countrycode
           WHERE instr(lower(s.place), lower(?1)) > 0 OR instr(lower(s.country), lower(?1)) > 0
           GROUP BY s.countrycode, s.place
           ORDER BY 6 DESC, s.place IS NULL, s.place LIMIT ?2"#,
        text,
        limit
    )
    .fetch_all(db.read())
    .await
    .map_err(|e| failed(&e))
}

/// The `limit` stations of the catalog that `filter` takes for `user`, the most voted first.
pub async fn stations(
    db: &Db,
    user: i64,
    filter: &Filter<'_>,
    limit: i64,
) -> Result<Vec<Summary>, String> {
    let fresh = filter.fresh;
    sqlx::query_as!(
        Summary,
        r#"SELECT s.uuid AS "id!: String", s.name, s.homepage, s.countrycode,
                  s.place AS "place?: String", s.tags, s.codec, s.bitrate,
                  0 AS "custom!: bool"
           FROM radio_stations AS s LEFT JOIN radio_countries AS c ON c.countrycode = s.countrycode
           WHERE (?1 IS NULL OR c.continent = ?1)
             AND (?2 IS NULL OR s.countrycode = ?2)
             AND (?3 IS NULL OR s.place = ?3 OR (?3 = '' AND s.place IS NULL))
             AND (?4 IS NULL OR instr(lower(s.name), lower(?4)) > 0)
             AND (NOT ?5 OR NOT EXISTS (
                 SELECT 1 FROM radio_history AS h WHERE h.user_id = ?6 AND h.station = s.uuid))
           ORDER BY s.votes DESC, s.clickcount DESC, s.name LIMIT ?7"#,
        filter.continent,
        filter.country,
        filter.place,
        filter.name,
        fresh,
        user,
        limit
    )
    .fetch_all(db.read())
    .await
    .map_err(|e| failed(&e))
}

/// A station of the catalog that worked at its last check and that `user` never started, drawn at
/// random; none once the user has heard them all.
pub async fn surprise(db: &Db, user: i64) -> Result<Option<Surprise>, String> {
    let row = sqlx::query!(
        r#"SELECT s.uuid AS "id!: String", s.name, s.homepage, s.countrycode,
                  s.place AS "place?: String", s.tags, s.codec, s.bitrate,
                  c.continent AS "continent?: String"
           FROM radio_stations AS s LEFT JOIN radio_countries AS c ON c.countrycode = s.countrycode
           WHERE s.lastcheckok = 1 AND NOT EXISTS (
               SELECT 1 FROM radio_history AS h WHERE h.user_id = ?1 AND h.station = s.uuid)
           ORDER BY random() LIMIT 1"#,
        user
    )
    .fetch_optional(db.read())
    .await
    .map_err(|e| failed(&e))?;
    Ok(row.map(|r| Surprise {
        station: Summary {
            id: r.id,
            name: r.name,
            homepage: r.homepage,
            countrycode: r.countrycode,
            place: r.place,
            tags: r.tags,
            codec: r.codec,
            bitrate: r.bitrate,
            custom: false,
        },
        continent: r.continent,
    }))
}

#[cfg(test)]
mod tests;
