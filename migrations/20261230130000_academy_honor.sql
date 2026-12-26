-- What an academy is worth: honor points to spend, the evaluation by the
-- apprentices, the daily ranking and the two shared experience buffs.

-- Letters of kind 3 go to the masters of the allied guilds.
ALTER TABLE personal_mail DROP CONSTRAINT IF EXISTS personal_mail_kind_check;
ALTER TABLE personal_mail ADD CONSTRAINT personal_mail_kind_check CHECK (kind IN (1, 2, 3));

CREATE TABLE local_academy_standing (
    character_id integer PRIMARY KEY REFERENCES characters(id) ON DELETE CASCADE,
    -- Falls when something is bought. The ledger local_academy_honor only grows.
    honor integer NOT NULL DEFAULT 0 CHECK (honor >= 0),
    evaluation integer NOT NULL DEFAULT 0 CHECK (evaluation >= 0),
    graduates integer NOT NULL DEFAULT 0 CHECK (graduates >= 0)
);
INSERT INTO local_academy_standing(character_id, honor, graduates)
SELECT c.id, coalesce(h.points, 0), coalesce(g.graduates, 0)
  FROM characters c
  LEFT JOIN (SELECT recipient, sum(points) AS points FROM local_academy_honor GROUP BY recipient) h ON h.recipient = c.id
  LEFT JOIN (SELECT guardian, count(*) AS graduates FROM local_academy_graduation GROUP BY guardian) g ON g.guardian = c.id
 WHERE h.points IS NOT NULL OR g.graduates IS NOT NULL;

-- One row says for which day the ranking below was made.
CREATE TABLE local_academy_ranking_day (
    one_row boolean PRIMARY KEY DEFAULT true CHECK (one_row),
    day date NOT NULL
);
CREATE TABLE local_academy_ranking (
    rank smallint PRIMARY KEY CHECK (rank BETWEEN 1 AND 50),
    character_id integer NOT NULL UNIQUE REFERENCES characters(id) ON DELETE CASCADE
);

-- The cumulated buff of an apprentice. It ends with the place in the academy.
CREATE TABLE local_academy_training (
    character_id integer PRIMARY KEY REFERENCES local_academy_member(character_id) ON DELETE CASCADE,
    started timestamptz NOT NULL DEFAULT now(),
    points integer NOT NULL CHECK (points > 0)
);
-- The accumulated buffs. Both sides must stay in the academy.
CREATE TABLE local_academy_share (
    character_id integer NOT NULL REFERENCES local_academy_member(character_id) ON DELETE CASCADE,
    source integer NOT NULL REFERENCES local_academy_member(character_id) ON DELETE CASCADE,
    expires timestamptz NOT NULL,
    points integer NOT NULL CHECK (points > 0),
    PRIMARY KEY (character_id, source)
);
CREATE INDEX local_academy_share_source ON local_academy_share(source);
