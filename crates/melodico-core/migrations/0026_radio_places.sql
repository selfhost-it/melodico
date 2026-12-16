-- Where each place of the radio catalog stands on the map, worked out at each update of the catalog:
-- a place, or a country alone (place NULL, among all the stations of the country), stands at the mean
-- of its stations in the cell of 1 degree of latitude and longitude that holds most of them.
CREATE TABLE radio_places (
    countrycode TEXT NOT NULL,
    place       TEXT,
    lat         REAL NOT NULL,
    long        REAL NOT NULL
) STRICT;

CREATE INDEX radio_places_place ON radio_places (countrycode, place);

-- The catalog already there gets its places now, not at its next update.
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
SELECT countrycode, place, lat, long FROM best WHERE rank = 1;
