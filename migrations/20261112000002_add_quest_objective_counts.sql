ALTER TABLE character_quests
    ADD COLUMN objective_counts smallint[] NOT NULL DEFAULT '{}',
    ADD CONSTRAINT character_quests_nonnegative_counts CHECK (
        array_position(objective_counts, NULL) IS NULL AND 0 <= ALL(objective_counts)
    );
