-- New: the race that the rider prepared last, with the level and the temper it came from. There
-- is at most one, by its key.
--
-- Nothing is rewritten.
CREATE TABLE last_race (
    seq INTEGER PRIMARY KEY,
    id TEXT NOT NULL UNIQUE,
    key TEXT UNIQUE,
    source TEXT NOT NULL,
    revision INTEGER NOT NULL,
    created_ms INTEGER NOT NULL,
    updated_ms INTEGER NOT NULL,
    data TEXT NOT NULL CHECK (json_valid(data))
) STRICT;
