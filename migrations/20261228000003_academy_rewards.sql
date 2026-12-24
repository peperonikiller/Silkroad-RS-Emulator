-- Extend the native roster. Unknown entry levels on existing seats stay NULL.
ALTER TABLE local_academy_member ADD COLUMN entry_level smallint CHECK (entry_level BETWEEN 1 AND 255);

-- One lifetime award per apprentice. Historical IDs must not prevent deletion
-- of a character or disbanding the academy. Character IDs are never recycled.
CREATE TABLE local_academy_graduation (
    apprentice integer PRIMARY KEY,
    guardian integer NOT NULL,
    entry_level smallint CHECK (entry_level BETWEEN 1 AND 39),
    graduated_at timestamptz NOT NULL DEFAULT now(),
    pending_xp integer NOT NULL CHECK (pending_xp >= 0)
);
CREATE INDEX local_academy_graduates ON local_academy_graduation(guardian);
CREATE TABLE local_academy_honor (
    apprentice integer NOT NULL REFERENCES local_academy_graduation(apprentice),
    recipient integer NOT NULL,
    points smallint NOT NULL CHECK (points BETWEEN 1 AND 39),
    PRIMARY KEY (apprentice, recipient)
);
CREATE INDEX local_academy_points ON local_academy_honor(recipient);
