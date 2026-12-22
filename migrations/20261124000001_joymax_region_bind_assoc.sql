-- Joymax-faithful Region-to-GameServer binding table (`_RefRegionBindAssocServer`)
-- assoc_server = 0 => Area is DISABLED and NOT loaded by any GameServer (zero RAM/CPU load)
-- assoc_server = 1..N => Area is loaded and simulated by GameServer #N

CREATE TABLE IF NOT EXISTS ref_region_bind_assoc_server (
    area_name     TEXT PRIMARY KEY,
    assoc_server  SMALLINT NOT NULL DEFAULT 0 CHECK (assoc_server >= 0),
    updated_at    TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);

CREATE TABLE IF NOT EXISTS cluster_gameservers (
    gs_id         SMALLINT PRIMARY KEY CHECK (gs_id >= 1),
    node_id       TEXT NOT NULL UNIQUE,
    ingress_addr  TEXT NOT NULL,
    description   TEXT NOT NULL DEFAULT '',
    enabled       BOOLEAN NOT NULL DEFAULT TRUE
);

INSERT INTO ref_region_bind_assoc_server (area_name, assoc_server) VALUES
    ('CHINA', 1),
    ('West_China', 1),
    ('Oasis_Kingdom', 1),
    ('Roc', 1),
    ('Eu', 1),
    ('Am', 1),
    ('Ca', 1),
    ('SD', 1),
    ('KingsValley', 1),
    ('DELTA', 1),
    ('Pharaoh', 1),
    ('TQ', 1),
    ('TEMPLE', 1),
    ('FORT_JA_AREA', 1),
    ('FORT_BJ_AREA', 1),
    ('FORT_HT_AREA', 1),
    ('FORT_CT_AREA', 1),
    ('ARENA_FLAG', 1),
    ('ARENA_SCORE', 1),
    ('ARENA_OCCUPY', 1),
    ('ARENA_JOB_WAR', 1),
    ('ARABIA_TOWN', 0),
    ('ARABIA_FIELD_01', 0),
    ('ARABIA_FIELD_02', 0),
    ('ARABIA_FIELD_03', 0),
    ('ARABIA_DUNGEON', 0),
    ('JUPITER_FIELD', 0),
    ('JUPITER_A', 0),
    ('JUPITER_B', 0),
    ('GOD_TOGUI', 0),
    ('GOD_WRECK_OUT', 0),
    ('GOD_WRECK_IN', 0)
ON CONFLICT (area_name) DO NOTHING;
