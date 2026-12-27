# Official data review and integration

Codex · Handoff · Roadmap 1, 5 and companions. Ready for merge and local deployment. A live character walkthrough remains open.

[Board claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8107768970) · [#118](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/118) · [#119](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/119) · [#121](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/121) · [Rust client #56](https://github.com/peperonikiller/Silkroad-Rust-Client/pull/56)

## Changes from review

- #118 retains the main branch Item Chest and timed skill changes alongside Trace marks, transformations and special resurrection. Removed unproven triple Berserk chance and extra weapon reach. Existing Berserk probability and the one-second mark refresh are local behavior.
- #119 uses enabled growth data, skill timing and satiety costs. Check the schema before taking logins. Persist rest and partial hunger time. Estimated passive hunger, equipment wear, guaranteed evolution and transfer require game.fellow-local-rates. Leave this off. Unsupported conversions preserve items.
- #121 selects Seals within equipment slots across all 12 bands. The [SRO Codex reference](https://srocodex.com/mechanics/drops) informs the 999 to 1 weights. Official server odds remain unverified. Retain existing elixir rates. Leave game.loot.local-drop-stats off for unconfirmed white and blue option distributions. Keep contributor pickup and tradeability corrections.
- Client #56 handles the new companion updates and rejection reasons. Updated the pet test packet and verified SP carry.

## Verification and rollout

- Combined all three on ae5096c including the contributor follow-ups through a4c9ed8 and e51b32e. Run locked library and binary tests for silkroad-agent, silkroad-agent-persistence, silkroad-protocol, silkroad-game-base, silkroad-data and silkroad-loot. 1,313 passed. Of 231 ignored by default, 24 selected checks passed separately using 1.696 data and a disposable PostgreSQL database with the new migration. These include skills, companions, mall regressions and pickup persistence.
- Checked all 1,000 equipment selections. Repeated the 200,000 kill simulation ten times after correcting the jewelry test for the existing minimum wire durability of one. Observed 14 Seals in 10,591 equipment drops.
- Client base 53a4ed8 with matching sibling server. 390 checks passed including interaction and view tests with NVIDIA features. 19 additional opt-in checks were not run.
- Back up the database, apply migrations/20261231000100_fellow_pets.sql, deploy configs/loot/base.ron and configs/loot/level-tokens.ron together and restart the updated game agent. Verify health and pack hashes. Leave F10 for the owner.

