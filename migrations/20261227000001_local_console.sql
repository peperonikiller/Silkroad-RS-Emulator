-- Rebuilt on first local catalogue use by each game agent. Media stays in Media.pk2.
CREATE UNLOGGED TABLE smc_item_lookup (
    server_id integer NOT NULL,
    item_id integer NOT NULL,
    code text NOT NULL,
    name text NOT NULL,
    icon text NOT NULL,
    stack_limit smallint NOT NULL CHECK (stack_limit > 0),
    required_level smallint NOT NULL,
    PRIMARY KEY (server_id, item_id)
);

-- Commit the receipt with the player change, so retrying cannot give an item twice.
CREATE TABLE smc_player_actions (
    request_id uuid PRIMARY KEY,
    created_at timestamptz NOT NULL DEFAULT now(),
    server_id integer NOT NULL,
    character_id integer NOT NULL,
    old_level smallint NOT NULL,
    old_sp integer NOT NULL,
    new_level smallint NOT NULL,
    new_sp integer NOT NULL,
    item_id integer,
    quantity integer
);
