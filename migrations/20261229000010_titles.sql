-- Titles that a character owns. The ids are those of reftitle.
CREATE TABLE character_titles (
    character_id integer NOT NULL REFERENCES characters(id) ON DELETE CASCADE,
    title_id integer NOT NULL CHECK (title_id > 0),
    gained_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (character_id, title_id)
);

-- The one title that others see. Only an owned title can be worn.
CREATE TABLE character_worn_title (
    character_id integer PRIMARY KEY,
    title_id integer NOT NULL,
    FOREIGN KEY (character_id, title_id) REFERENCES character_titles(character_id, title_id) ON DELETE CASCADE
);

-- Progress towards a title. The ids are those of refachievementcondition.
CREATE TABLE character_title_progress (
    character_id integer NOT NULL REFERENCES characters(id) ON DELETE CASCADE,
    condition_id integer NOT NULL CHECK (condition_id > 0),
    amount bigint NOT NULL CHECK (amount > 0),
    PRIMARY KEY (character_id, condition_id)
);
