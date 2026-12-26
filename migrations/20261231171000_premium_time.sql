-- Activation-relative allowances. A strike charges the union of 20-second windows.
ALTER TABLE character_boosters DROP CONSTRAINT character_boosters_kind_check;
ALTER TABLE character_boosters ADD CONSTRAINT character_boosters_kind_check CHECK(kind BETWEEN 1 AND 6);
ALTER TABLE character_boosters
    ADD COLUMN ticket_day bigint NOT NULL DEFAULT 0 CHECK(ticket_day>=0),
    ADD COLUMN ticket_spent bigint NOT NULL DEFAULT 0 CHECK(ticket_spent>=0),
    ADD COLUMN ticket_carry bigint NOT NULL DEFAULT 0 CHECK(ticket_carry>=0),
    ADD COLUMN ticket_hit bigint NOT NULL DEFAULT 0 CHECK(ticket_hit>=0);
