-- One row for each string that was brought to its target or stopped by the guard.
CREATE TABLE action (
    id        INTEGER PRIMARY KEY,
    run_id    INTEGER NOT NULL REFERENCES run (id),
    key       INTEGER NOT NULL CHECK (key BETWEEN 1 AND 88),
    string    INTEGER NOT NULL CHECK (string BETWEEN 1 AND 3),
    target_hz REAL NOT NULL CHECK (target_hz > 0),
    -- NULL when the string was not read.
    from_hz   REAL CHECK (from_hz > 0),
    to_hz     REAL CHECK (to_hz > 0),
    outcome   TEXT NOT NULL CHECK (outcome IN
        ('done', 'no_response', 'wrong_way', 'too_high', 'blind', 'too_low')),
    made_at   INTEGER NOT NULL,
    CHECK (outcome <> 'done' OR to_hz IS NOT NULL)
) STRICT;
CREATE INDEX action_by_run ON action (run_id, key, string);
