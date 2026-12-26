-- Gold receipts are committed alongside the character save, just like item grants.
ALTER TABLE smc_player_actions ADD COLUMN old_gold bigint, ADD COLUMN new_gold bigint;
