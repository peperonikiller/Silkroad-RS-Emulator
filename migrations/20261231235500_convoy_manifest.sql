-- A route and a manifest are fixed when funding closes. Route 0 keeps
-- already announced journeys on their old itinerary to Donwhang.
ALTER TABLE job_caravans
    ADD COLUMN origin smallint NOT NULL DEFAULT 0 CHECK (origin BETWEEN 0 AND 4),
    ADD COLUMN animals smallint NOT NULL DEFAULT 1 CHECK (animals BETWEEN 1 AND 6);
CREATE TABLE job_caravan_carts (
    trip bigint NOT NULL REFERENCES job_caravans(id) ON DELETE CASCADE,
    slot smallint NOT NULL CHECK (slot BETWEEN 0 AND 5),
    leg smallint NOT NULL CHECK (leg BETWEEN 0 AND 7),
    waypoint smallint NOT NULL DEFAULT 0 CHECK (waypoint >= 0),
    hp integer CHECK (hp >= 0),
    load integer NOT NULL CHECK (load > 0),
    cargo integer NOT NULL CHECK (cargo BETWEEN 0 AND load),
    phase text NOT NULL DEFAULT 'moving' CHECK (phase IN ('moving','arrived','lost')),
    PRIMARY KEY(trip,slot)
);
INSERT INTO job_caravan_carts(trip,slot,leg,waypoint,hp,load,cargo)
    SELECT id,0,leg,waypoint,hp,boxes,boxes FROM job_caravans WHERE phase='moving';

-- A contribution can cover many pouch loads, including during the warning.
ALTER TABLE characters DROP CONSTRAINT job_run_balance,
    ALTER COLUMN job_consign_count TYPE integer,
    ADD CONSTRAINT job_run_balance CHECK (
        ((job_consign_count = 0 AND job_consign_due = 0) OR
         (job_consign_count > 0 AND job_consign_due > 0)) AND
        (NOT job_target_trade OR (specialty_boxes > 0 AND job_consign_count = 0))
    );
