-- Keep existing account role grants unchanged. Only the character-scoped path selects this group.
ALTER TABLE game_role_command_grants
    DROP CONSTRAINT game_role_command_grants_command_id_check,
    DROP CONSTRAINT game_role_command_grants_role_check,
    ADD CONSTRAINT game_role_command_grants_role_check CHECK (role IN ('gm','ga','em','character_gm')),
    ADD CONSTRAINT game_role_command_grants_command_id_check CHECK (command_id IN (1,2,4,6,7,8,14,15,20,72));
INSERT INTO game_role_command_grants (role,command_id)
SELECT 'character_gm',id FROM unnest(ARRAY[1,2,4,6,7,8,14,15,20,72]) AS id;
