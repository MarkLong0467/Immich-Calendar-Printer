-- How an uploaded background sits on the page: 'cover' fills it and trims the
-- rest, 'stretch' reshapes it to fit, 'contain' shows all of it unchanged.
ALTER TABLE project ADD COLUMN background_fit TEXT NOT NULL DEFAULT 'cover';
-- NULL: the calendar's.
ALTER TABLE project_page ADD COLUMN background_fit TEXT;
