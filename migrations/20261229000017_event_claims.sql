-- How often a character used an event in the current day or opening. The row is
-- written in the transaction that gives the reward. A new period starts again at 1.
CREATE TABLE character_event_claims (
    character_id INTEGER NOT NULL REFERENCES characters(id) ON DELETE CASCADE,
    event VARCHAR(64) NOT NULL,
    period TIMESTAMP NOT NULL,
    uses INTEGER NOT NULL CHECK (uses > 0),
    PRIMARY KEY (character_id, event)
);
