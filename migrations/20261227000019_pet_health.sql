-- NULL means a legacy pet that has never taken damage. Zero means dead.
ALTER TABLE character_pets ADD COLUMN hp bigint CHECK (hp BETWEEN 0 AND 4294967295);
