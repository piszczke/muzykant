-- Frequencies are in Hz. Cents depend on the curve, so they are never stored.
CREATE TABLE piano (
    id         INTEGER PRIMARY KEY,
    name       TEXT NOT NULL,
    model      TEXT NOT NULL DEFAULT '',
    notes      TEXT NOT NULL DEFAULT '',
    a4_hz      REAL NOT NULL CHECK (a4_hz BETWEEN 380 AND 480),
    string_map TEXT NOT NULL,
    created_at INTEGER NOT NULL
) STRICT;

CREATE TABLE run (
    id            INTEGER PRIMARY KEY,
    piano_id      INTEGER NOT NULL REFERENCES piano (id),
    kind          TEXT NOT NULL CHECK (kind IN ('diagnosis', 'pitch_raise', 'fine', 'verification')),
    a4_hz         REAL NOT NULL,
    temperament   TEXT NOT NULL DEFAULT 'equal',
    device        TEXT NOT NULL,
    temperature_c REAL,
    humidity_pct  REAL,
    started_at    INTEGER NOT NULL,
    finished_at   INTEGER
) STRICT;

-- Only confident readings get here; there is no row, and never a zero, for a failed strike.
CREATE TABLE strike (
    id          INTEGER PRIMARY KEY,
    run_id      INTEGER NOT NULL REFERENCES run (id),
    key         INTEGER NOT NULL CHECK (key BETWEEN 1 AND 88),
    -- From the left, starting at 1; NULL when the whole chorus sounded.
    string      INTEGER CHECK (string BETWEEN 1 AND 3),
    f1_hz       REAL NOT NULL CHECK (f1_hz > 0),
    confidence  REAL NOT NULL CHECK (confidence BETWEEN 0.5 AND 1),
    dsp_version INTEGER NOT NULL,
    -- The whole reading: B, partials, separate strings.
    measurement TEXT NOT NULL,
    wav         TEXT NOT NULL,
    discarded   INTEGER NOT NULL DEFAULT 0 CHECK (discarded IN (0, 1)),
    struck_at   INTEGER NOT NULL
) STRICT;
CREATE INDEX strike_by_run ON strike (run_id, key);

CREATE TABLE skipped_key (
    run_id INTEGER NOT NULL REFERENCES run (id),
    key    INTEGER NOT NULL CHECK (key BETWEEN 1 AND 88),
    PRIMARY KEY (run_id, key)
) STRICT;

CREATE TABLE curve (
    id      INTEGER PRIMARY KEY,
    run_id  INTEGER NOT NULL REFERENCES run (id),
    version INTEGER NOT NULL,
    data    TEXT NOT NULL,
    made_at INTEGER NOT NULL
) STRICT;
