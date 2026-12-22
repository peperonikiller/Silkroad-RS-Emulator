CREATE TABLE IF NOT EXISTS personal_mail (
 id BIGSERIAL PRIMARY KEY,
 recipient INTEGER NOT NULL REFERENCES characters(id) ON DELETE CASCADE,
 sender VARCHAR(32) NOT NULL,
 subject TEXT NOT NULL,
 body TEXT NOT NULL,
 sent TIMESTAMPTZ NOT NULL DEFAULT now(),
 opened BOOLEAN NOT NULL DEFAULT false
);
CREATE INDEX IF NOT EXISTS personal_mail_inbox ON personal_mail(recipient,id DESC);
