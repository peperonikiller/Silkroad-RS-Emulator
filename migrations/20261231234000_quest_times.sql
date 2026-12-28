-- due_at: when a quest with a time limit fails, or when waiting for something is over. Seconds
-- since 1970, so that signing out does not stop the clock.
-- supplied_day: the UTC day on which the giver last refilled the tools of a quest.
ALTER TABLE character_quests
    ADD COLUMN due_at BIGINT,
    ADD COLUMN supplied_day INT;
