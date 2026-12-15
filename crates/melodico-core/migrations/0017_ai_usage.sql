-- The AI calls of each user, per function and day (LIR-305): a call counts before it starts, and
-- stops at the daily limits in settings (key ai.limits). See docs/ai.md.
CREATE TABLE ai_usage (
    user_id  INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    function TEXT NOT NULL
        CHECK (function IN ('track_match', 'smart_from_text', 'cover_prompt', 'cover_image')),
    -- YYYY-MM-DD in the server's local time.
    day      TEXT NOT NULL,
    count    INTEGER NOT NULL CHECK (count > 0),
    PRIMARY KEY (user_id, function, day)
) STRICT;

-- The server's limit sums the calls of a day.
CREATE INDEX ai_usage_day ON ai_usage (day, function);
