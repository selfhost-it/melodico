-- The sort keys of artists, albums and tracks fold case and accents, and put the names that start
-- with no letter first (LIR-485). SQLite cannot fold accents: while this table exists, each start
-- writes them again in Rust and drops it in the same transaction, so a start stopped before the end
-- writes them at the next one (crates/melodico-core/src/db/migrate/sort_keys.rs).
CREATE TABLE sort_keys_pending (x INTEGER);
