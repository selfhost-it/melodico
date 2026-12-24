-- Add the wide genre for the last measurement only.
INSERT INTO genres (id, name, name_norm) VALUES (21, 'Common', 'common');
INSERT INTO track_genres (track_id, genre_id, position)
    SELECT id, 21, 1 + (id % 17 = 0) FROM tracks WHERE id % 10 <> 0;
