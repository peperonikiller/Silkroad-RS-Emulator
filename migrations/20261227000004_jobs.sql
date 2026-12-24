-- The job itself stays in user_servers.job, because it belongs to the account
-- on one server. This table keeps what a character has reached in that job.
-- Leaving the job removes the rows of all characters of the account.
CREATE TABLE character_jobs (
    character_id integer PRIMARY KEY REFERENCES characters(id) ON DELETE CASCADE,
    server_id integer NOT NULL,
    alias varchar(12) NOT NULL,
    level smallint NOT NULL DEFAULT 1 CHECK (level BETWEEN 1 AND 255),
    exp bigint NOT NULL DEFAULT 0 CHECK (exp >= 0),
    rank smallint NOT NULL DEFAULT 0 CHECK (rank BETWEEN 0 AND 255)
);

CREATE UNIQUE INDEX character_jobs_server_id_lower_alias_uindex ON character_jobs (server_id, lower(alias));
