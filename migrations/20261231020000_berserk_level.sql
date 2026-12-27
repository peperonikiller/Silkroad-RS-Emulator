-- The rank of the berserk mode, from the quests of the Test Arena and those after them.
-- The client has names for ranks 1 to 6. The quests give 1 to 4.
ALTER TABLE characters ADD COLUMN berserk_level SMALLINT NOT NULL DEFAULT 0 CHECK (berserk_level BETWEEN 0 AND 6);
