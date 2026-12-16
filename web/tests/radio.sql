-- The radio catalog of the Playwright tests (server.sh, radio-*.spec.ts): a few stations
-- on three continents. Their URLs lead nowhere; radio-live.spec.ts plays a station of its own.
INSERT INTO radio_stations (uuid, name, url, url_resolved, homepage, favicon, countrycode, country,
  state, language, tags, codec, bitrate, geo_lat, geo_long, votes, clickcount, lastcheckok, place)
VALUES
  ('e2e-roma-jazz', 'Roma Jazz', 'http://192.0.2.1/roma-jazz', '', '', '', 'IT', 'Italy', 'Roma',
   'italian', 'jazz,swing', 'MP3', 128, 41.9, 12.5, 90, 10, 1, 'Roma'),
  ('e2e-roma-rock', 'Tevere Rock', 'http://192.0.2.1/tevere-rock', '', '', '', 'IT', 'Italy', 'Roma',
   'italian', 'rock', 'AAC', 96, 41.8, 12.4, 40, 5, 1, 'Roma'),
  ('e2e-milano-pop', 'Navigli Pop', 'http://192.0.2.1/navigli-pop', '', '', '', 'IT', 'Italy',
   'Milano', 'italian', 'pop', 'MP3', 192, 45.5, 9.2, 30, 3, 1, 'Milano'),
  ('e2e-paris-news', 'Seine Info', 'http://192.0.2.1/seine-info', '', '', '', 'FR', 'France',
   'Paris', 'french', 'news,talk', 'AAC', 64, 48.9, 2.3, 50, 8, 1, 'Paris'),
  ('e2e-boston-indie', 'Harbor FM', 'http://192.0.2.1/harbor-fm', '', '', '', 'US', 'United States',
   'Boston', 'english', 'indie', 'AAC', 128, 42.4, -71.1, 70, 9, 1, 'Boston'),
  ('e2e-rio-samba', 'Samba Rio', 'http://192.0.2.1/samba-rio', '', '', '', 'BR', 'Brazil',
   'Rio De Janeiro', 'portuguese', 'samba', 'MP3', 128, -22.9, -43.2, 20, 2, 1, 'Rio De Janeiro');

-- Where the places stand on the map, as an update of the catalog works it out: the mean of their
-- stations in the cell of 1 degree that holds most of them.
INSERT INTO radio_places (countrycode, place, lat, long)
VALUES ('IT', 'Roma', 41.85, 12.45), ('IT', 'Milano', 45.5, 9.2), ('FR', 'Paris', 48.9, 2.3),
  ('US', 'Boston', 42.4, -71.1), ('BR', 'Rio De Janeiro', -22.9, -43.2),
  ('IT', NULL, 41.85, 12.45), ('FR', NULL, 48.9, 2.3), ('US', NULL, 42.4, -71.1),
  ('BR', NULL, -22.9, -43.2);
