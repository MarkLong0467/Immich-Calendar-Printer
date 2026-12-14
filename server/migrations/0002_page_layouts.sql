-- Several photos per page, and a background per page.
-- Photos move from project_page into page_photo (one row per slot); existing
-- photos become slot 0 of a "single" layout.

CREATE TABLE page_photo (
    project_id  TEXT NOT NULL REFERENCES project(id) ON DELETE CASCADE,
    page        INTEGER NOT NULL CHECK (page BETWEEN 0 AND 12),
    slot        INTEGER NOT NULL CHECK (slot BETWEEN 0 AND 5),
    source      TEXT NOT NULL CHECK (source IN ('immich','upload')),
    asset_id    TEXT,
    upload_id   TEXT REFERENCES upload(id),
    picked_by   TEXT REFERENCES user(id),
    asset_w     INTEGER,
    asset_h     INTEGER,
    crop_x      REAL NOT NULL DEFAULT 0,
    crop_y      REAL NOT NULL DEFAULT 0,
    crop_w      REAL NOT NULL DEFAULT 1,
    crop_h      REAL NOT NULL DEFAULT 1,
    PRIMARY KEY (project_id, page, slot)
);

INSERT INTO page_photo(project_id, page, slot, source, asset_id, upload_id, picked_by, asset_w, asset_h, crop_x, crop_y, crop_w, crop_h)
SELECT project_id, page, 0, source, asset_id, upload_id, picked_by, asset_w, asset_h, crop_x, crop_y, crop_w, crop_h
FROM project_page WHERE source IS NOT NULL;

CREATE TABLE project_page_new (
    project_id   TEXT NOT NULL REFERENCES project(id) ON DELETE CASCADE,
    page         INTEGER NOT NULL CHECK (page BETWEEN 0 AND 12),
    photo_layout TEXT NOT NULL DEFAULT 'single',
    -- NULL: use the calendar's background.
    theme        TEXT,
    background_upload_id TEXT REFERENCES upload(id),
    note         TEXT,
    PRIMARY KEY (project_id, page)
);

INSERT INTO project_page_new(project_id, page, note) SELECT project_id, page, note FROM project_page;
DROP TABLE project_page;
ALTER TABLE project_page_new RENAME TO project_page;
