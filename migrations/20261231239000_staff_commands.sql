-- More commands of 7010 can be granted: 3 ToTown, 5 Stat, 13 Ban (disconnects), 16 PosTo and WP,
-- 17 RecallUser, 18 RecallGuild, 31 MoveToNPC. No role receives one here. Developers have all.
ALTER TABLE game_role_command_grants
    DROP CONSTRAINT game_role_command_grants_command_id_check,
    ADD CONSTRAINT game_role_command_grants_command_id_check
        CHECK (command_id IN (1,2,3,4,5,6,7,8,13,14,15,16,17,18,20,31,72));
