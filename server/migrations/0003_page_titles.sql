-- Per-page heading and photo framing.
-- title_text NULL shows the month name (or the calendar's name on the cover).
ALTER TABLE project_page ADD COLUMN title_text TEXT;
ALTER TABLE project_page ADD COLUMN title_pos TEXT NOT NULL DEFAULT 'standard';
ALTER TABLE project_page ADD COLUMN title_style TEXT NOT NULL DEFAULT 'serif';
ALTER TABLE project_page ADD COLUMN title_ink TEXT NOT NULL DEFAULT 'light';
ALTER TABLE project_page ADD COLUMN framed INTEGER NOT NULL DEFAULT 0;
