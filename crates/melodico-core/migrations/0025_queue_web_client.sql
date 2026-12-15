-- The web player names itself "melodico web" in the play queue too, as in the plays (LIR-508).
UPDATE play_queue SET changed_by = 'melodico web' WHERE changed_by = 'Melodico web';
