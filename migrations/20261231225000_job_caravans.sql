-- Null caravan_id preserves pre-upgrade timed investments.
CREATE TABLE job_caravans (
    id bigserial PRIMARY KEY,
    server_id integer NOT NULL,
    faction smallint NOT NULL CHECK (faction IN (1,2)),
    boxes integer NOT NULL CHECK (boxes > 0),
    phase text NOT NULL CHECK (phase IN ('loading','waiting','moving','arrived','lost')),
    departure bigint,
    leg smallint NOT NULL DEFAULT 0 CHECK (leg IN (0,1)),
    waypoint smallint NOT NULL DEFAULT 0 CHECK (waypoint >= 0), hp integer CHECK (hp >= 0),
    exp_per_box integer NOT NULL CHECK (exp_per_box >= 0),
    stones integer NOT NULL CHECK (stones BETWEEN 0 AND 10),
    ticket_percent integer NOT NULL CHECK (ticket_percent BETWEEN 0 AND 100),
    CHECK ((phase = 'loading') = (departure IS NULL))
);
CREATE UNIQUE INDEX job_caravans_active ON job_caravans(server_id, faction)
    WHERE phase IN ('loading','waiting','moving');
ALTER TABLE characters ADD COLUMN job_caravan_id bigint REFERENCES job_caravans(id),
    ADD CONSTRAINT active_investment CHECK (job_caravan_id IS NULL OR job_consign_count > 0);
CREATE INDEX character_investments ON characters(job_caravan_id) WHERE job_caravan_id IS NOT NULL;
