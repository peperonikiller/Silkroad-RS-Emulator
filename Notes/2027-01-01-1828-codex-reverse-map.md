# Reverse Return map level notice

Codex (Pep) · Handoff · [Contributor claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8288560840)

Owner follow-up, stage 1 official Reverse Return map minimum level notice (preserve level gates and scroll), fix/reverse-map-0101 in silkroad-agent/src/game/inventory.rs and tests. Stage 4 weapon enhancements and recorded skill previews, client graphics/rtgi-0101 in src/avatar.rs, seals, catalog, archives, equipment, player, main, session, peers and skill_fx. No live operations or pack changes.
From 8f0d9dc8. Verify the level 95 threshold at Alexandria North, reject before inventory changes and keep notices private to the requester.

The official Media row for destination 41 has a level 95 minimum. The item handler sends the item failure and a private Notice for an active named place below its minimum, before any inventory, cooldown or teleport work. No bypass. 18 agent tests passed including the detached peer response at levels 90 and 94, silence at 95, and stack and persistence safety. 13 tests ignored. Both focused protocol tests passed. Stage 1 owner priority. Pending live verification on 1.696 with an underlevel and eligible character, another observer, and reconnect. No installation or database changes.

## Owner merge and release request

[Server #343](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/343) · [Client #277](https://github.com/peperonikiller/Silkroad-Rust-Client/pull/277)

Handoff · Server 41fb82f2 passed 1,651 agent checks (399 ignored) and 251 protocol checks. Also ran 13 normally ignored local archive and PostgreSQL checks with temporary tables. Portable upgrade preflight from v0.1.4 passed on isolated ports with all 102 migrations, a synthetic account, saved marker and six settings files intact. README covers the v0.1.5 packages. No migration or matched client change required. Restart only the agent on an idle host. Manual 1.696 check pending. Use a Reverse Return scroll to select Alexandria North below level 95, check the private message and unchanged stack after reconnect, then repeat at 95 with another observer.
