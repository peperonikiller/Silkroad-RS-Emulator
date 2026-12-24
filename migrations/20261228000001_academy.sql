-- Opt-in local Academy. Settlement records survive closing an academy.
CREATE TABLE academy (
    id serial PRIMARY KEY,
    guardian integer UNIQUE NOT NULL REFERENCES characters(id) ON DELETE RESTRICT,
    recruiting boolean NOT NULL DEFAULT true
);
CREATE TABLE academy_member (
    character_id integer PRIMARY KEY REFERENCES characters(id) ON DELETE RESTRICT,
    academy_id integer NOT NULL REFERENCES academy(id) ON DELETE CASCADE,
    entry_level smallint NOT NULL CHECK (entry_level BETWEEN 1 AND 255),
    role smallint NOT NULL CHECK (role BETWEEN 1 AND 3),
    CHECK ((role=1 AND entry_level<40) OR (role=2 AND entry_level BETWEEN 40 AND 59)
        OR (role=3 AND entry_level>=60))
);
CREATE INDEX academy_roster ON academy_member(academy_id, role);
CREATE UNIQUE INDEX academy_one_guardian ON academy_member(academy_id) WHERE role=3;
CREATE TABLE academy_graduation (
    apprentice integer PRIMARY KEY REFERENCES characters(id) ON DELETE RESTRICT,
    guardian integer NOT NULL REFERENCES characters(id) ON DELETE RESTRICT,
    entry_level smallint NOT NULL CHECK (entry_level BETWEEN 1 AND 39),
    graduated_at timestamptz NOT NULL DEFAULT now()
);
CREATE TABLE academy_honor (
    apprentice integer NOT NULL REFERENCES academy_graduation(apprentice),
    recipient integer NOT NULL REFERENCES characters(id) ON DELETE RESTRICT,
    points smallint NOT NULL CHECK (points BETWEEN 1 AND 39),
    PRIMARY KEY (apprentice, recipient)
);
CREATE INDEX academy_honor_recipient ON academy_honor(recipient);

-- Caller supplies the authenticated character and locked live level/pouch.
-- No level, fee, balance, reward amount or recipient comes from the packet.
CREATE FUNCTION academy_command(actor integer, op integer, expected integer,
                               live_level integer, pouch bigint)
RETURNS text LANGUAGE plpgsql AS $$
DECLARE
    realm integer; owner_id integer; camp integer; grade integer; joined integer;
    master integer; accepting boolean; award integer;
BEGIN
    SELECT server_id,user_id INTO realm,owner_id FROM characters
      WHERE id=actor AND deletion_end IS NULL FOR UPDATE;
    IF NOT FOUND THEN RETURN 'Character unavailable'; END IF;
    IF op=1 THEN
        IF expected<>0 OR EXISTS(SELECT FROM academy_member WHERE character_id=actor)
            THEN RETURN 'Already in an academy'; END IF;
        IF live_level<60 THEN RETURN 'Level 60 required'; END IF;
        IF pouch<100000 THEN RETURN 'You need 100,000 gold'; END IF;
        INSERT INTO academy(guardian) VALUES(actor) RETURNING id INTO camp;
        INSERT INTO academy_member VALUES(actor,camp,live_level,3);
        UPDATE characters SET gold=pouch-100000 WHERE id=actor;
        RETURN 'Academy created';
    END IF;
    -- Serialize final-seat races, closure and all awards against the same roster.
    SELECT a.guardian,a.recruiting INTO master,accepting
      FROM academy a JOIN characters g ON g.id=a.guardian
      WHERE a.id=expected AND g.server_id=realm AND g.deletion_end IS NULL FOR UPDATE OF a;
    IF NOT FOUND THEN RETURN 'Academy unavailable'; END IF;
    SELECT academy_id,role,entry_level INTO camp,grade,joined
      FROM academy_member WHERE character_id=actor;
    IF op=2 THEN
        IF camp IS NOT NULL THEN RETURN 'Already in an academy'; END IF;
        IF NOT accepting THEN RETURN 'Recruiting is closed'; END IF;
        IF live_level>=60 THEN RETURN 'Level 60 or higher cannot enroll'; END IF;
        IF EXISTS(SELECT FROM academy_member m JOIN characters c ON c.id=m.character_id
                  WHERE m.academy_id=expected AND c.user_id=owner_id)
            THEN RETURN 'One member per account'; END IF;
        grade := CASE WHEN live_level<40 THEN 1 ELSE 2 END;
        IF grade=1 AND EXISTS(SELECT FROM academy_graduation WHERE apprentice=actor)
            THEN RETURN 'Already graduated'; END IF;
        IF (SELECT count(*) FROM academy_member WHERE academy_id=expected AND role=grade)
                >= (CASE WHEN grade=1 THEN 5 ELSE 2 END)
            THEN RETURN 'No free slots for this role'; END IF;
        INSERT INTO academy_member VALUES(actor,expected,live_level,grade);
        RETURN 'Joined academy';
    END IF;
    IF camp IS DISTINCT FROM expected THEN RETURN 'Refresh your membership'; END IF;
    IF op=3 AND grade=1 THEN
        IF live_level<40 THEN RETURN 'Reach level 40 to graduate'; END IF;
        INSERT INTO academy_graduation(apprentice,guardian,entry_level)
          VALUES(actor,master,joined) ON CONFLICT DO NOTHING;
        IF NOT FOUND THEN RETURN 'Already graduated'; END IF;
        award := CASE WHEN joined<30 THEN 40-joined ELSE 0 END;
        IF award>0 THEN
            INSERT INTO academy_honor VALUES(actor,master,award);
            INSERT INTO academy_honor
              SELECT actor,character_id,award/10 FROM academy_member
              WHERE academy_id=camp AND role=2 AND award>=10;
        END IF;
        DELETE FROM academy_member WHERE character_id=actor;
        RETURN format('Graduated. Guardian earned %s Honor.',award);
    ELSIF op=4 AND grade<3 THEN
        DELETE FROM academy_member WHERE character_id=actor;
        RETURN 'Left academy';
    ELSIF op IN (5,6) AND grade=3 THEN
        UPDATE academy SET recruiting=(op=5) WHERE id=camp;
        RETURN 'Recruitment updated';
    ELSIF op=7 AND grade=3 THEN
        IF EXISTS(SELECT FROM academy_member WHERE academy_id=camp AND role<>3)
            THEN RETURN 'Members must leave first'; END IF;
        DELETE FROM academy WHERE id=camp;
        RETURN 'Academy closed';
    END IF;
    RETURN 'Action unavailable for your role';
END $$;
