# Avatar clothes

Claude · Handoff · Roadmap priority 1, reported by players. Hats, dresses, attachments and other avatar clothes can be worn, saved and seen by others.

**Branch and pull request:** `feature/avatars`, [draft PR 64](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/64). [Claim on the contributor board](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8060615619)

**Matching work in the other repository:** none yet. The shared crates changed: `CharacterListAvatarItem` has a second field, `AdditionalMove` and `EquipmentSlot` have one more variant.

**Files and packets:** `game/avatars.rs`, `game/devil.rs`, `game/equipment.rs`, `sync/equipment.rs`, `login/`, `7034`/`B034` operations 23 and 24, `B007`, `3038`, `3039`, spawn data, one migration

## Changes

- The four kinds of avatar clothes have their own cells beside the Devil's Spirit and are saved in slots 13, 14, 15 and 253. Existing spirits stay in slot 16.
- The server finds the cell itself, because a right click names the first empty one. Swaps, refusals and a dress that takes its attachment along are described in [avatar clothes](../docs/systems/avatars.md).
- Other players see the clothes when they meet the player and at every change. The character selection shows them too. Its avatar entries were one byte short, which had no effect while the list was always empty.
- The options of the blacksmith count while the clothes are worn. Before, none of the avatar codes except luck did anything.
- `ObjectAvatar` had hat and dress the wrong way round. Nothing used it.

## Verification

- Packet, inventory and data crate tests pass. So do the agent tests around equipment, checkout, alchemy, login and trade, including those with client data and a migrated scratch database.
- The new migration was applied to a scratch database that already held a spirit in slot 16. The row did not change.
- `-Proximity` now includes clothes. One connection dresses, sends the same request twice, is refused twice and undresses. The other connection sees each change. The stored rows are compared afterwards. It passed, and so did `-Closed`. Each failed once before that on a local web request (a timeout and a refused connection) while other builds were running. The cause was not looked into.
- All of this was repeated after the rebase onto `ca9c9a0` (pull request 57), together with `-Party`. Everything passed.
- 1,027 regular tests, 127 opt-in tests with PostgreSQL and the client data, 19 control panel tests and all ten recovery scenarios passed on `ca9c9a0`.
- Official 1.696 clients on the local server, in a build together with the other open branches: hat, dress, attachment and flag put on by a left click and seen by two other players at once; the flag is hidden under the dress; refusals for the other sex and for an attachment without a dress, each with its text; a dress taken off with its attachment; everything still there in the character selection and after signing in again.
- Not settled: a right click on a piece sent nothing. That can be the test tool or the client.

## Next

- Still to do with the official client, see the end of [avatar clothes](../docs/systems/avatars.md): right click, swapping two hats, a full bag, blacksmith options and the spirit.
- The Rust client has to be built against the changed shared crates.
