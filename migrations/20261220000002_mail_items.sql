-- Attachments are issued by the server only. One reference and stack per post.
ALTER TABLE personal_mail
 ADD COLUMN IF NOT EXISTS kind smallint NOT NULL DEFAULT 1 CHECK (kind IN (1,2)),
 ADD COLUMN IF NOT EXISTS item_ref integer CHECK(item_ref>0),
 ADD COLUMN IF NOT EXISTS quantity smallint NOT NULL DEFAULT 1 CHECK(quantity>0),
 ADD COLUMN IF NOT EXISTS claimed boolean NOT NULL DEFAULT false;
