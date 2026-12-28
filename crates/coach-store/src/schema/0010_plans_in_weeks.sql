-- Plans in weeks: a plan has a length and a standing, its sessions are rows of their own at a
-- week and a day (`plan_session`), and an entry of the calendar that following put there names
-- its slot (`slot`). The data is converted by `plans_in_weeks.rs`, after this.
CREATE TABLE plan_session (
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
CREATE INDEX plan_session_plan ON plan_session (plan);

-- A generated column that refers cannot be added to a table: it is made anew. Nothing
-- refers to it.
CREATE TABLE planned_session_new (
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
    ride TEXT GENERATED ALWAYS AS (data ->> '$.ride') STORED UNIQUE REFERENCES ride (id),
    slot TEXT GENERATED ALWAYS AS (data ->> '$.slot') STORED REFERENCES plan_session (id)
) STRICT;
INSERT INTO planned_session_new (seq, id, key, source, revision, created_ms, updated_ms, data)
SELECT seq, id, key, source, revision, created_ms, updated_ms, data FROM planned_session;
DROP TABLE planned_session;
ALTER TABLE planned_session_new RENAME TO planned_session;
CREATE INDEX planned_session_date ON planned_session (date);
CREATE INDEX planned_session_plan ON planned_session (plan);
CREATE INDEX planned_session_slot ON planned_session (slot);
