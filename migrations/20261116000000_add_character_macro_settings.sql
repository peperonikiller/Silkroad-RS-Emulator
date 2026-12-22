CREATE TABLE character_macro_settings (
    character_id integer NOT NULL REFERENCES characters(id) ON DELETE CASCADE,
    section smallint NOT NULL CHECK (section BETWEEN 0 AND 2),
    header_option smallint CHECK (header_option BETWEEN 0 AND 255),
    config bytea NOT NULL CHECK (octet_length(config) BETWEEN 4 AND 650),
    PRIMARY KEY (character_id, section)
);
