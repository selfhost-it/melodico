//! What the radio page shows of the catalog: the stations by continent, the places
//! on the map with their stations, the search of a place or a station, and a station never heard
//! ("Sorprendimi").

use crate::metrics::Sql;
use std::collections::BTreeMap;

use serde::Serialize;

use super::Summary;
use crate::db::Db;

/// The catalog at a glance: its stations, and the continents with their countries.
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
    /// Its countries with stations, the most first.
    pub countries: Vec<Country>,
}

#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
#[schema(as = RadioCountry)]
pub struct Country {
    /// ISO 3166-1 alpha-2.
    pub countrycode: String,
    /// Where most of its stations are, as for a [`Place`]; none when no station has coordinates.
    pub lat: Option<f64>,
    pub long: Option<f64>,
    /// All its stations, with a place or without.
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
    /// The mean of the coordinates of its stations in the cell of 1 degree that holds most of them
    /// (for the country alone, most of the stations of the country); none when no station has them.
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

/// The stations and countries of the catalog, and the continents with their countries.
pub async fn overview(db: &Db) -> Result<Overview, String> {
    let _operation = Sql::RadioCatalog.operation();
    let totals = Sql::RadioCatalog
        .query(
            sqlx::query!(
                r#"SELECT count(*) AS "stations!: i64",
                  count(DISTINCT NULLIF(countrycode, '')) AS "countries!: i64"
           FROM radio_stations"#
            )
            .fetch_one(&mut *db.read().acquire().await.map_err(|e| failed(&e))?),
        )
        .await
        .map_err(|e| failed(&e))?;
    let rows = Sql::RadioCatalog
        .query(
            sqlx::query!(
                r#"WITH found AS (
               SELECT countrycode, count(*) AS stations FROM radio_stations GROUP BY countrycode
           )
           SELECT c.continent AS "continent!: String", c.countrycode AS "countrycode!: String",
                  l.lat AS "lat?: f64", l.long AS "long?: f64", f.stations AS "stations!: i64"
           FROM found AS f
           JOIN radio_countries AS c ON c.countrycode = f.countrycode
           LEFT JOIN radio_places AS l ON l.countrycode = f.countrycode AND l.place IS NULL
           ORDER BY f.stations DESC, f.countrycode"#
            )
            .fetch_all(&mut *db.read().acquire().await.map_err(|e| failed(&e))?),
        )
        .await
        .map_err(|e| failed(&e))?;
    let mut by_code: BTreeMap<String, Vec<Country>> = BTreeMap::new();
    for row in rows {
        by_code.entry(row.continent).or_default().push(Country {
            countrycode: row.countrycode,
            lat: row.lat,
            long: row.long,
            stations: row.stations,
        });
    }
    let mut continents: Vec<Continent> = by_code
        .into_iter()
        .map(|(code, countries)| Continent {
            code,
            stations: countries.iter().map(|c| c.stations).sum(),
            countries,
        })
        .collect();
    continents.sort_by_key(|c| std::cmp::Reverse(c.stations));
    Ok(Overview {
        stations: totals.stations,
        countries: totals.countries,
        continents,
    })
}

/// The `limit` places that `filter` takes, with the most stations first, at the coordinates the last
/// update of the catalog gave them (`radio_places`). `name` is part of the name of the place or of the
/// English name of its country; `fresh` changes nothing. In one country the stations without a place
/// take a row only when the places with a name leave one: the page lists these alone.
pub async fn places(db: &Db, filter: &Filter<'_>, limit: i64) -> Result<Vec<Place>, String> {
    sqlx::query_as!(
        Place,
        r#"WITH chosen AS (
               SELECT c.continent, s.countrycode, s.place, count(*) AS stations
               FROM radio_stations AS s JOIN radio_countries AS c ON c.countrycode = s.countrycode
               WHERE (?1 IS NULL OR c.continent = ?1)
                 AND (?2 IS NULL OR instr(lower(s.place), lower(?2)) > 0
                      OR instr(lower(s.country), lower(?2)) > 0)
                 AND (?4 IS NULL OR s.countrycode = ?4)
                 AND (?5 IS NULL OR s.place = ?5 OR (?5 = '' AND s.place IS NULL))
               GROUP BY s.countrycode, s.place
               ORDER BY ?4 IS NOT NULL AND s.place IS NULL, 4 DESC, s.place IS NULL, s.place
               LIMIT ?3
           )
           SELECT p.continent AS "continent!: String", p.countrycode AS "countrycode!: String",
                  p.place AS "place?: String", l.lat AS "lat?: f64", l.long AS "long?: f64",
                  p.stations AS "stations!: i64"
           FROM chosen AS p
           LEFT JOIN radio_places AS l ON l.countrycode = p.countrycode AND l.place IS p.place
           ORDER BY p.stations DESC, p.place IS NULL, p.place"#,
        filter.continent,
        filter.name,
        limit,
        filter.country,
        filter.place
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
    Sql::RadioCatalog
        .query(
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
            .fetch_all(&mut *db.read().acquire().await.map_err(|e| failed(&e))?),
        )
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
