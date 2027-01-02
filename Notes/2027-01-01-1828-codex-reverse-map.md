# Reverse Return map level notice

Codex (Pep) · In progress · [Contributor claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8288560840)

Owner follow-up, stage 1 official Reverse Return map minimum level notice (preserve level gates and scroll), fix/reverse-map-0101 in silkroad-agent/src/game/inventory.rs and tests. Stage 4 weapon enhancements and recorded skill previews, client graphics/rtgi-0101 in src/avatar.rs, seals, catalog, archives, equipment, player, main, session, peers and skill_fx. No live operations or pack changes.
From 8f0d9dc8. Verify the level 95 threshold at Alexandria North, reject before inventory changes and keep notices private to the requester.

The official Media row for destination 41 has a level 95 minimum. The item handler sends the item failure and a private Notice for an active named place below its minimum, before any inventory, cooldown or teleport work. No bypass. 18 agent tests passed including the detached peer response at levels 90 and 94, silence at 95, and stack and persistence safety. 13 tests ignored. Both focused protocol tests passed. Stage 1 owner priority. Pending live verification on 1.696 with an underlevel and eligible character, another observer, and reconnect. No installation or database changes.

## Owner merge and release request

PR verification · Server 41fb82f2 passed 18 focused agent checks, two protocol checks and 13 local pack/database checks including temporary Reverse Return tables. Client 9dfa45e passed the NVIDIA suite again (862 passed, 79 ignored). Comparing Sky #274 Help layout in src/windows.rs. The other four open client branches integrate without textual conflicts. Finch’s separate timing branch was not available on origin. No changes to packet layout, damage or asset packs. Owner requested server and client releases after updates.
