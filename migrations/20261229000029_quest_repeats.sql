-- Quests that can be done again: how often a quest was finished, on which UTC
-- day it was finished last (days since 1970-01-01), and whether a job quest was
-- taken in Safe Mode. A finished quest that is taken again keeps its row.
ALTER TABLE character_quests
    ADD COLUMN completions integer NOT NULL DEFAULT 0 CHECK (completions >= 0),
    ADD COLUMN completed_day integer,
    ADD COLUMN safe_mode boolean NOT NULL DEFAULT false;

UPDATE character_quests SET completions = 1 WHERE state = 3;
