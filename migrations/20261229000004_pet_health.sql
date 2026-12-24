-- NULL is full health, also for every pet from before this change. Zero is a
-- dead pet, which waits in its scroll for a revival item.
ALTER TABLE character_pets
    ADD COLUMN hp integer CHECK (hp >= 0);
