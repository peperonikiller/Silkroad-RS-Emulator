# Rusty at the fountain and full-page storage

Codex (Pep) · Handoff · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8184480625) · Owner assigned, server feature/rusty-fountain from aeee918a. No client repository changes.

## Changes

Personal 7034/02 deposits use the next available tab on a full page if a first-cell deposit would swap. Includes deliberate drags onto the same slot by owner choice. Guild storage, stack merges, other swaps and the existing fee and transaction checks are unchanged. See storage_checkout.rs, its tests and docs/npc-merchants.md. Local commit 474684a7.

NPC 60002 at Jangan 6425, 1053 has standard Talk and Exit with one project greeting. No rewards. See docs/rusty-rat.md, tools/rusty_fountain.py, tools/npc_dialogue.py, npc-dialogue and npc-rotations. NPC model and both stand clips have their own paths. Private packs stay out of Git.

## Verification and next checks

Installed the 1.710 delta and matching agent after all three warnings. 1,485 agent tests passed, 360 ignored. Separate staged checks passed for Jangan NPC placement and menu, storage rules and full schedule startup. Parsed the rig, meshes, textures and 16 tracks of animation. Verified all 14 downloads, the 751-file release chain and live gateway 709 to 710 and 710 current. Agent healthy. No schema or protocol changes.

The official client showed the rat facing the railing. Check his corrected heading in the plaza, greeting, idle and page rollover after reopening and reconnecting. The launcher chain now uses all eight supported releases. Consolidate a baseline before adding another linked step. Changed the server spawn heading from 0 to 32768. No further asset change required.

## Combined release

Owner assigned. Server [PR #225](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/225) on aeee918a, stage 2. Combined suite passed 1,490 tests plus 11 separate pack and database tests, 35 web checks and desktop and mobile browser fixtures. The spawn test verifies the plaza heading. Official visual and reconnect checks remain open. Deploy the paired agent and website with the existing 1.710 data.
