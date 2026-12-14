-- App-wide settings (Immich address, holiday region, setup state)
CREATE TABLE setting (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

-- People who sign in through Immich. id is the Immich user id.
CREATE TABLE user (
    id             TEXT PRIMARY KEY,
    name           TEXT NOT NULL,
    email          TEXT NOT NULL,
    immich_key     TEXT,            -- AES-256-GCM encrypted, base64
    immich_key_id  TEXT,
    connected_at   TEXT NOT NULL
);

CREATE TABLE session (
    token_hash  TEXT PRIMARY KEY,
    user_id     TEXT NOT NULL REFERENCES user(id) ON DELETE CASCADE,
    expires_at  TEXT NOT NULL
);

CREATE TABLE key_date (
    id          TEXT PRIMARY KEY,
    name        TEXT NOT NULL,
    kind        TEXT NOT NULL CHECK (kind IN ('birthday','anniversary','event','once')),
    month       INTEGER NOT NULL CHECK (month BETWEEN 1 AND 12),
    day         INTEGER NOT NULL CHECK (day BETWEEN 1 AND 31),
    start_year  INTEGER,
    colour      TEXT,
    show        INTEGER NOT NULL DEFAULT 1,
    created_at  TEXT NOT NULL,
    updated_at  TEXT NOT NULL
);

CREATE TABLE date_override (
    id           TEXT PRIMARY KEY,
    key_date_id  TEXT NOT NULL REFERENCES key_date(id) ON DELETE CASCADE,
    year         INTEGER NOT NULL,
    label        TEXT,
    hidden       INTEGER NOT NULL DEFAULT 0,
    UNIQUE (key_date_id, year)
);

CREATE TABLE upload (
    id          TEXT PRIMARY KEY,
    kind        TEXT NOT NULL CHECK (kind IN ('photo','background')),
    path        TEXT NOT NULL,
    width       INTEGER NOT NULL,
    height      INTEGER NOT NULL,
    sha256      TEXT NOT NULL,
    created_at  TEXT NOT NULL
);

CREATE TABLE project (
    id              TEXT PRIMARY KEY,
    name            TEXT NOT NULL,
    year            INTEGER NOT NULL,
    paper           TEXT NOT NULL DEFAULT 'A4' CHECK (paper IN ('A5','A4','A3')),
    week_start      INTEGER NOT NULL DEFAULT 1,
    title           TEXT NOT NULL DEFAULT '',
    theme           TEXT NOT NULL DEFAULT 'seasonal',
    theme_strength  TEXT NOT NULL DEFAULT 'soft',
    background_upload_id TEXT REFERENCES upload(id),
    layout          TEXT NOT NULL DEFAULT 'photo-top',
    bleed           INTEGER NOT NULL DEFAULT 0,
    show_holidays   INTEGER NOT NULL DEFAULT 1,
    show_extras     INTEGER NOT NULL DEFAULT 1,
    created_at      TEXT NOT NULL,
    updated_at      TEXT NOT NULL
);

CREATE TABLE project_page (
    project_id  TEXT NOT NULL REFERENCES project(id) ON DELETE CASCADE,
    page        INTEGER NOT NULL CHECK (page BETWEEN 0 AND 12),
    source      TEXT CHECK (source IN ('immich','upload')),
    asset_id    TEXT,
    upload_id   TEXT REFERENCES upload(id),
    picked_by   TEXT REFERENCES user(id),
    asset_w     INTEGER,
    asset_h     INTEGER,
    crop_x      REAL NOT NULL DEFAULT 0,
    crop_y      REAL NOT NULL DEFAULT 0,
    crop_w      REAL NOT NULL DEFAULT 1,
    crop_h      REAL NOT NULL DEFAULT 1,
    note        TEXT,
    PRIMARY KEY (project_id, page)
);

CREATE TABLE render (
    id          TEXT PRIMARY KEY,
    project_id  TEXT NOT NULL REFERENCES project(id) ON DELETE CASCADE,
    status      TEXT NOT NULL CHECK (status IN ('queued','running','done','failed')),
    progress    INTEGER NOT NULL DEFAULT 0,
    message     TEXT,
    pdf_path    TEXT,
    pages       INTEGER,
    bytes       INTEGER,
    error       TEXT,
    created_at  TEXT NOT NULL,
    finished_at TEXT
);

CREATE INDEX render_project ON render(project_id, created_at);
