-- Existing and newly submitted reports with no admin decision read as Open.
-- Posting permissions do not include INSERT on this field.
ALTER TABLE road_topics ADD COLUMN IF NOT EXISTS bug_status text
    CHECK (bug_status IS NULL OR (board='bugs' AND bug_status IN ('Open','In Progress','Fixed','Closed')));
GRANT UPDATE(bug_status) ON road_topics TO rusty_website;
