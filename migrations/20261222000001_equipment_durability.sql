-- NULL is pristine (including existing items). Zero means broken.
ALTER TABLE character_items ADD COLUMN IF NOT EXISTS durability integer CHECK (durability >= 0);
ALTER TABLE account_chest_items ADD COLUMN IF NOT EXISTS durability integer CHECK (durability >= 0);
