-- Run with psql -v ON_ERROR_STOP=1. Only session-local tables and functions exist.
BEGIN;
SET LOCAL search_path TO pg_temp;
CREATE TEMP TABLE characters(id integer PRIMARY KEY,server_id integer,charname text,deletion_end timestamp);
INSERT INTO characters VALUES (1,1,'Alice'),(2,1,'Bob'),(3,1,'Carl'),(4,1,'Dave'),(5,1,'Eve'),(6,2,'Far');
ALTER TABLE characters ADD COLUMN level smallint DEFAULT 20, ADD COLUMN gold bigint DEFAULT 5000000, ADD COLUMN character_type int DEFAULT 1907, ADD COLUMN region int DEFAULT 25255;
