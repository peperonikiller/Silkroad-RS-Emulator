ALTER TABLE characters ADD COLUMN return_teleport_id INTEGER
    CHECK (return_teleport_id BETWEEN 1 AND 65535);
