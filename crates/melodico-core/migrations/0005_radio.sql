-- The radio-browser catalog (LIR-285). The job radio_catalog fills a new table and swaps it in
-- whole, so no other table may reference radio_stations with a foreign key.
CREATE TABLE radio_stations (
    -- stationuuid of radio-browser.
    uuid         TEXT PRIMARY KEY NOT NULL,
    name         TEXT NOT NULL,
    url          TEXT NOT NULL,
    url_resolved TEXT NOT NULL,
    homepage     TEXT NOT NULL,
    favicon      TEXT NOT NULL,
    -- ISO 3166-1 alpha-2, upper case.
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
    -- The city or region on the map: the state, normalized, else the most common place of the
    -- stations of the same country around the same coordinates. NULL: the station is in its country.
    place        TEXT
) STRICT;

CREATE INDEX radio_stations_place ON radio_stations (countrycode, place);

-- The continent of each country (ISO 3166-1 alpha-2, and XK for Kosovo): AF Africa, AN Antarctica,
-- AS Asia, EU Europe, NA North America, OC Oceania, SA South America.
CREATE TABLE radio_countries (
    countrycode TEXT PRIMARY KEY NOT NULL,
    continent   TEXT NOT NULL CHECK (continent IN ('AF', 'AN', 'AS', 'EU', 'NA', 'OC', 'SA'))
) STRICT, WITHOUT ROWID;

INSERT INTO radio_countries (countrycode, continent) VALUES
    ('AO', 'AF'), ('BF', 'AF'), ('BI', 'AF'), ('BJ', 'AF'), ('BW', 'AF'), ('CD', 'AF'), ('CF', 'AF'), ('CG', 'AF'),
    ('CI', 'AF'), ('CM', 'AF'), ('CV', 'AF'), ('DJ', 'AF'), ('DZ', 'AF'), ('EG', 'AF'), ('EH', 'AF'), ('ER', 'AF'),
    ('ET', 'AF'), ('GA', 'AF'), ('GH', 'AF'), ('GM', 'AF'), ('GN', 'AF'), ('GQ', 'AF'), ('GW', 'AF'), ('KE', 'AF'),
    ('KM', 'AF'), ('LR', 'AF'), ('LS', 'AF'), ('LY', 'AF'), ('MA', 'AF'), ('MG', 'AF'), ('ML', 'AF'), ('MR', 'AF'),
    ('MU', 'AF'), ('MW', 'AF'), ('MZ', 'AF'), ('NA', 'AF'), ('NE', 'AF'), ('NG', 'AF'), ('RE', 'AF'), ('RW', 'AF'),
    ('SC', 'AF'), ('SD', 'AF'), ('SH', 'AF'), ('SL', 'AF'), ('SN', 'AF'), ('SO', 'AF'), ('SS', 'AF'), ('ST', 'AF'),
    ('SZ', 'AF'), ('TD', 'AF'), ('TG', 'AF'), ('TN', 'AF'), ('TZ', 'AF'), ('UG', 'AF'), ('YT', 'AF'), ('ZA', 'AF'),
    ('ZM', 'AF'), ('ZW', 'AF'),
    ('AQ', 'AN'), ('BV', 'AN'), ('GS', 'AN'), ('HM', 'AN'), ('TF', 'AN'),
    ('AE', 'AS'), ('AF', 'AS'), ('AM', 'AS'), ('AZ', 'AS'), ('BD', 'AS'), ('BH', 'AS'), ('BN', 'AS'), ('BT', 'AS'),
    ('CC', 'AS'), ('CN', 'AS'), ('CX', 'AS'), ('GE', 'AS'), ('HK', 'AS'), ('ID', 'AS'), ('IL', 'AS'), ('IN', 'AS'),
    ('IO', 'AS'), ('IQ', 'AS'), ('IR', 'AS'), ('JO', 'AS'), ('JP', 'AS'), ('KG', 'AS'), ('KH', 'AS'), ('KP', 'AS'),
    ('KR', 'AS'), ('KW', 'AS'), ('KZ', 'AS'), ('LA', 'AS'), ('LB', 'AS'), ('LK', 'AS'), ('MM', 'AS'), ('MN', 'AS'),
    ('MO', 'AS'), ('MV', 'AS'), ('MY', 'AS'), ('NP', 'AS'), ('OM', 'AS'), ('PH', 'AS'), ('PK', 'AS'), ('PS', 'AS'),
    ('QA', 'AS'), ('SA', 'AS'), ('SG', 'AS'), ('SY', 'AS'), ('TH', 'AS'), ('TJ', 'AS'), ('TL', 'AS'), ('TM', 'AS'),
    ('TR', 'AS'), ('TW', 'AS'), ('UZ', 'AS'), ('VN', 'AS'), ('YE', 'AS'),
    ('AD', 'EU'), ('AL', 'EU'), ('AT', 'EU'), ('AX', 'EU'), ('BA', 'EU'), ('BE', 'EU'), ('BG', 'EU'), ('BY', 'EU'),
    ('CH', 'EU'), ('CY', 'EU'), ('CZ', 'EU'), ('DE', 'EU'), ('DK', 'EU'), ('EE', 'EU'), ('ES', 'EU'), ('FI', 'EU'),
    ('FO', 'EU'), ('FR', 'EU'), ('GB', 'EU'), ('GG', 'EU'), ('GI', 'EU'), ('GR', 'EU'), ('HR', 'EU'), ('HU', 'EU'),
    ('IE', 'EU'), ('IM', 'EU'), ('IS', 'EU'), ('IT', 'EU'), ('JE', 'EU'), ('LI', 'EU'), ('LT', 'EU'), ('LU', 'EU'),
    ('LV', 'EU'), ('MC', 'EU'), ('MD', 'EU'), ('ME', 'EU'), ('MK', 'EU'), ('MT', 'EU'), ('NL', 'EU'), ('NO', 'EU'),
    ('PL', 'EU'), ('PT', 'EU'), ('RO', 'EU'), ('RS', 'EU'), ('RU', 'EU'), ('SE', 'EU'), ('SI', 'EU'), ('SJ', 'EU'),
    ('SK', 'EU'), ('SM', 'EU'), ('UA', 'EU'), ('VA', 'EU'), ('XK', 'EU'),
    ('AG', 'NA'), ('AI', 'NA'), ('AW', 'NA'), ('BB', 'NA'), ('BL', 'NA'), ('BM', 'NA'), ('BQ', 'NA'), ('BS', 'NA'),
    ('BZ', 'NA'), ('CA', 'NA'), ('CR', 'NA'), ('CU', 'NA'), ('CW', 'NA'), ('DM', 'NA'), ('DO', 'NA'), ('GD', 'NA'),
    ('GL', 'NA'), ('GP', 'NA'), ('GT', 'NA'), ('HN', 'NA'), ('HT', 'NA'), ('JM', 'NA'), ('KN', 'NA'), ('KY', 'NA'),
    ('LC', 'NA'), ('MF', 'NA'), ('MQ', 'NA'), ('MS', 'NA'), ('MX', 'NA'), ('NI', 'NA'), ('PA', 'NA'), ('PM', 'NA'),
    ('PR', 'NA'), ('SV', 'NA'), ('SX', 'NA'), ('TC', 'NA'), ('TT', 'NA'), ('US', 'NA'), ('VC', 'NA'), ('VG', 'NA'),
    ('VI', 'NA'),
    ('AS', 'OC'), ('AU', 'OC'), ('CK', 'OC'), ('FJ', 'OC'), ('FM', 'OC'), ('GU', 'OC'), ('KI', 'OC'), ('MH', 'OC'),
    ('MP', 'OC'), ('NC', 'OC'), ('NF', 'OC'), ('NR', 'OC'), ('NU', 'OC'), ('NZ', 'OC'), ('PF', 'OC'), ('PG', 'OC'),
    ('PN', 'OC'), ('PW', 'OC'), ('SB', 'OC'), ('TK', 'OC'), ('TO', 'OC'), ('TV', 'OC'), ('UM', 'OC'), ('VU', 'OC'),
    ('WF', 'OC'), ('WS', 'OC'),
    ('AR', 'SA'), ('BO', 'SA'), ('BR', 'SA'), ('CL', 'SA'), ('CO', 'SA'), ('EC', 'SA'), ('FK', 'SA'), ('GF', 'SA'),
    ('GY', 'SA'), ('PE', 'SA'), ('PY', 'SA'), ('SR', 'SA'), ('UY', 'SA'), ('VE', 'SA');
