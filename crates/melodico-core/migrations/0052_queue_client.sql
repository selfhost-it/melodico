-- Keep the last sequence of up to eight pages per listener. The latest row owns automatic saves.
CREATE TABLE queue_save_order (
    user_id   INTEGER NOT NULL REFERENCES play_queue (user_id) ON DELETE CASCADE,
    client_id INTEGER NOT NULL,
    sequence  INTEGER,
    PRIMARY KEY (user_id, client_id)
) STRICT;

-- -1 stands for a client without a page identifier, including existing queues.
INSERT INTO queue_save_order (user_id, client_id) SELECT user_id, -1 FROM play_queue;
