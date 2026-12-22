CREATE TABLE character_quests (
    character_id integer NOT NULL REFERENCES characters(id) ON DELETE CASCADE,
    quest_id integer NOT NULL CHECK (quest_id > 0),
    state smallint NOT NULL CHECK (state IN (1, 2, 3)),
    reward_pending boolean NOT NULL DEFAULT false CHECK (NOT reward_pending OR state = 3),
    PRIMARY KEY (character_id, quest_id)
);
