-- Allow explicit grants for additional GM controls. Preserve all assignments.
ALTER TABLE game_role_command_grants
    DROP CONSTRAINT game_role_command_grants_command_id_check,
    ADD CONSTRAINT game_role_command_grants_command_id_check
        CHECK (command_id IN (1,2,3,4,5,6,7,8,10,12,13,14,15,16,17,18,20,23,24,27,28,29,30,31,43,67,71,72));
