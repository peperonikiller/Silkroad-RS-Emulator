-- Names can change hands, so the limit of letters per sender counts by ID.
-- Older letters keep NULL: whether their name still belongs to the character
-- who wrote them is not certain.
ALTER TABLE personal_mail ADD COLUMN sender_id integer REFERENCES characters(id) ON DELETE SET NULL;
CREATE INDEX personal_mail_sender ON personal_mail(sender_id) WHERE sender_id IS NOT NULL;
