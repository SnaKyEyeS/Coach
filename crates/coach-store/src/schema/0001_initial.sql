-- Every entity has the same envelope and its content as JSON in `data`. What
-- queries need of the content are generated columns: they cannot disagree with it.
--
-- seq       order of creation
-- id        UUID version 7, as text
-- key       natural key where there is one (see Entity::key)
-- revision  counts the changes, from 1
-- *_ms      milliseconds since the Unix epoch
--
-- A column that refers to another table is a reference that must hold. Weaker
-- links (the workout a session was copied from, what a log entry is about) stay
-- in the content: what they point to may go.

-- Which areas changed how often: see change.rs.
CREATE TABLE area (
    name TEXT PRIMARY KEY,
    version INTEGER NOT NULL
) STRICT, WITHOUT ROWID;

CREATE TABLE setting (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL CHECK (json_valid(value)),
    source TEXT NOT NULL,
    updated_ms INTEGER NOT NULL
) STRICT, WITHOUT ROWID;

CREATE TABLE profile_entry (
    seq INTEGER PRIMARY KEY,
    id TEXT NOT NULL UNIQUE,
    key TEXT UNIQUE,
    source TEXT NOT NULL,
    revision INTEGER NOT NULL,
    created_ms INTEGER NOT NULL,
    updated_ms INTEGER NOT NULL,
    data TEXT NOT NULL CHECK (json_valid(data))
) STRICT;

CREATE TABLE bike (
    seq INTEGER PRIMARY KEY,
    id TEXT NOT NULL UNIQUE,
    key TEXT UNIQUE,
    source TEXT NOT NULL,
    revision INTEGER NOT NULL,
    created_ms INTEGER NOT NULL,
    updated_ms INTEGER NOT NULL,
    data TEXT NOT NULL CHECK (json_valid(data))
) STRICT;

CREATE TABLE device (
    seq INTEGER PRIMARY KEY,
    id TEXT NOT NULL UNIQUE,
    key TEXT UNIQUE,
    source TEXT NOT NULL,
    revision INTEGER NOT NULL,
    created_ms INTEGER NOT NULL,
    updated_ms INTEGER NOT NULL,
    data TEXT NOT NULL CHECK (json_valid(data))
) STRICT;

CREATE TABLE plan (
    seq INTEGER PRIMARY KEY,
    id TEXT NOT NULL UNIQUE,
    key TEXT UNIQUE,
    source TEXT NOT NULL,
    revision INTEGER NOT NULL,
    created_ms INTEGER NOT NULL,
    updated_ms INTEGER NOT NULL,
    data TEXT NOT NULL CHECK (json_valid(data))
) STRICT;

CREATE TABLE workout (
    seq INTEGER PRIMARY KEY,
    id TEXT NOT NULL UNIQUE,
    key TEXT UNIQUE,
    source TEXT NOT NULL,
    revision INTEGER NOT NULL,
    created_ms INTEGER NOT NULL,
    updated_ms INTEGER NOT NULL,
    data TEXT NOT NULL CHECK (json_valid(data)),
    plan TEXT GENERATED ALWAYS AS (data ->> '$.plan') STORED REFERENCES plan (id)
) STRICT;
CREATE INDEX workout_plan ON workout (plan);

CREATE TABLE course (
    seq INTEGER PRIMARY KEY,
    id TEXT NOT NULL UNIQUE,
    key TEXT UNIQUE,
    source TEXT NOT NULL,
    revision INTEGER NOT NULL,
    created_ms INTEGER NOT NULL,
    updated_ms INTEGER NOT NULL,
    data TEXT NOT NULL CHECK (json_valid(data))
) STRICT;

CREATE TABLE ride (
    seq INTEGER PRIMARY KEY,
    id TEXT NOT NULL UNIQUE,
    key TEXT UNIQUE,
    source TEXT NOT NULL,
    revision INTEGER NOT NULL,
    created_ms INTEGER NOT NULL,
    updated_ms INTEGER NOT NULL,
    data TEXT NOT NULL CHECK (json_valid(data)),
    date TEXT GENERATED ALWAYS AS (data ->> '$.facts.date') VIRTUAL
) STRICT;
CREATE INDEX ride_date ON ride (date);

CREATE TABLE planned_session (
    seq INTEGER PRIMARY KEY,
    id TEXT NOT NULL UNIQUE,
    key TEXT UNIQUE,
    source TEXT NOT NULL,
    revision INTEGER NOT NULL,
    created_ms INTEGER NOT NULL,
    updated_ms INTEGER NOT NULL,
    data TEXT NOT NULL CHECK (json_valid(data)),
    date TEXT GENERATED ALWAYS AS (data ->> '$.date') VIRTUAL,
    plan TEXT GENERATED ALWAYS AS (data ->> '$.plan') STORED REFERENCES plan (id),
    ride TEXT GENERATED ALWAYS AS (data ->> '$.ride') STORED UNIQUE REFERENCES ride (id)
) STRICT;
CREATE INDEX planned_session_date ON planned_session (date);
CREATE INDEX planned_session_plan ON planned_session (plan);

CREATE TABLE proposal (
    seq INTEGER PRIMARY KEY,
    id TEXT NOT NULL UNIQUE,
    key TEXT UNIQUE,
    source TEXT NOT NULL,
    revision INTEGER NOT NULL,
    created_ms INTEGER NOT NULL,
    updated_ms INTEGER NOT NULL,
    data TEXT NOT NULL CHECK (json_valid(data)),
    status TEXT GENERATED ALWAYS AS (data ->> '$.status') VIRTUAL
) STRICT;
CREATE INDEX proposal_status ON proposal (status);

CREATE TABLE log_entry (
    seq INTEGER PRIMARY KEY,
    id TEXT NOT NULL UNIQUE,
    key TEXT UNIQUE,
    source TEXT NOT NULL,
    revision INTEGER NOT NULL,
    created_ms INTEGER NOT NULL,
    updated_ms INTEGER NOT NULL,
    data TEXT NOT NULL CHECK (json_valid(data)),
    date TEXT GENERATED ALWAYS AS (data ->> '$.date') VIRTUAL
) STRICT;
CREATE INDEX log_entry_date ON log_entry (date);

CREATE TABLE conversation (
    seq INTEGER PRIMARY KEY,
    id TEXT NOT NULL UNIQUE,
    key TEXT UNIQUE,
    source TEXT NOT NULL,
    revision INTEGER NOT NULL,
    created_ms INTEGER NOT NULL,
    updated_ms INTEGER NOT NULL,
    data TEXT NOT NULL CHECK (json_valid(data))
) STRICT;

CREATE TABLE message (
    seq INTEGER PRIMARY KEY,
    id TEXT NOT NULL UNIQUE,
    key TEXT UNIQUE,
    source TEXT NOT NULL,
    revision INTEGER NOT NULL,
    created_ms INTEGER NOT NULL,
    updated_ms INTEGER NOT NULL,
    data TEXT NOT NULL CHECK (json_valid(data)),
    conversation TEXT GENERATED ALWAYS AS (data ->> '$.conversation')
        STORED REFERENCES conversation (id)
) STRICT;
CREATE INDEX message_conversation ON message (conversation);

CREATE TABLE sync_state (
    seq INTEGER PRIMARY KEY,
    id TEXT NOT NULL UNIQUE,
    key TEXT UNIQUE,
    source TEXT NOT NULL,
    revision INTEGER NOT NULL,
    created_ms INTEGER NOT NULL,
    updated_ms INTEGER NOT NULL,
    data TEXT NOT NULL CHECK (json_valid(data)),
    target TEXT GENERATED ALWAYS AS (data ->> '$.target') VIRTUAL,
    waiting_since TEXT GENERATED ALWAYS AS (data ->> '$.pending.since') VIRTUAL
) STRICT;
CREATE INDEX sync_state_waiting ON sync_state (target, waiting_since);
