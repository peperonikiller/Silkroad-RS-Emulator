CREATE TABLE game_user_roles (
    user_id integer PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    role text NOT NULL CHECK (role IN ('player', 'gm', 'ga', 'em', 'developer'))
);

CREATE TABLE game_role_command_grants (
    role text NOT NULL CHECK (role IN ('gm', 'ga', 'em')),
    command_id smallint NOT NULL CHECK (command_id IN (6, 7, 14, 15)),
    PRIMARY KEY (role, command_id)
);
