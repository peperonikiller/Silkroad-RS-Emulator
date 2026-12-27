-- The pet row stays in place so its inventory and fellow progression follow it.
-- A stored pet must survive deletion of the depositing character.
ALTER TABLE character_pets
    ALTER COLUMN character_id DROP NOT NULL,
    ADD COLUMN storage_user_id integer REFERENCES users(id) ON DELETE CASCADE,
    ADD CONSTRAINT pet_one_owner CHECK ((character_id IS NULL) <> (storage_user_id IS NULL)),
    ADD CONSTRAINT stored_pet_dismissed CHECK (storage_user_id IS NULL OR (NOT summoned AND scroll_ref > 0));

CREATE INDEX character_pets_storage_user_idx ON character_pets (storage_user_id)
    WHERE storage_user_id IS NOT NULL;
