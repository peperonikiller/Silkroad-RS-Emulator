-- Pictures of 16 by 16 pixels, one palette number each. Clients keep a picture
-- under its number, so a new picture always takes a new number.
CREATE SEQUENCE local_crest_number AS integer;
CREATE TABLE local_guild_crest (
    guild_id integer PRIMARY KEY REFERENCES local_guild(id) ON DELETE CASCADE,
    number integer NOT NULL UNIQUE DEFAULT nextval('local_crest_number'),
    pixels bytea NOT NULL CHECK (octet_length(pixels) = 256)
);
CREATE TABLE local_alliance_crest (
    alliance_id integer PRIMARY KEY REFERENCES local_alliance(id) ON DELETE CASCADE,
    number integer NOT NULL UNIQUE DEFAULT nextval('local_crest_number'),
    pixels bytea NOT NULL CHECK (octet_length(pixels) = 256)
);
