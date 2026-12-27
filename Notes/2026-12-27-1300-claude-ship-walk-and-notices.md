# Walking in the Forgotten World, lost announcements and fellow pets

Claude · Handoff · Found while playing main `85aeafb` in the official client, assigned by RobinNoop.

**Branch:** `fix/ship-walk-and-notices`

**Pull request:** [164](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/164)

**Claim:** [Contributor board](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8126924018)

**Matching work in the other repository:** none. The Rust client registers `300C` and `3422` through the shared crate with the next server revision. `CallRow::entries_left` is now `level`, the Rust client does not use it.

**Files and packets:** `agent/system.rs`, `game/instance`, `game/item_exchange/equipment.rs`, `game/companions/fellow/growth.rs`, `game/race_quest_tests.rs`, `net/registry.rs`, `silkroad-data/itemdata.rs`, `silkroad-protocol/{world,dungeon,fellow}.rs`, `300C`, `3422`, `B519`

## Changes

- In a copy the server ignored each click whose target lay in another map square. Nobody could leave the first square of the wrecks, of Togui Village or of the Pharaoh's Tomb. Now the whole map of the copy is open.
- `300C` had no encoder in the registry since the first import. The server dropped the announcements of uniques, the warnings before a dungeon closes, and the news of the tomb and the temple. A new test checks that every server message has an encoder.
- The summon window has a column "Level". The server sent the entries left there.
- The equipment exchange takes items with a plus and keeps it. The client never refused them, only the server did.
- A broken row with more than 6,553 strength or intelligence stopped a debug build of the server. It counts without an overflow now.
- **A fellow pet crashed the official client.** Its combat values went out as `30CA`. That is another message: the client aborts on it when the pet is not in view yet (009E1A5D, seen twice: at a login and right after a call). At other times the window of the pet showed wrong numbers. The right number is `3422`.
- `chargrowdata.txt` numbers its rows in the first column. The server read only row 1, so 16 of 17 pet models grew like a plain one, with 200 health instead of 360.
- Only a saddle from the Item Mall can be ridden, as in the client.
- The race check of the quests leaves out the lamp quests. They have level ranges and a test of their own.

## Verification

Full run on `0a1bd37` with a database and the live script client: 1,548 regular and 294 database tests, the mall test and all 12 scenarios passed.

Not run:

- `full_schedule_winter_bosses_and_so_ok` and `packed_seasonal_exchanges_and_bosses` need a data pack with the winter bosses. The `Media.pk2` of 1.696 has none from level 110 on, so with this pack those bosses do not appear either.
- `gm_is_limited_to_the_selected_slot` needs a prepared GM character.
- Seven portal test files need npm packages.

Official client on `85aeafb`, before these fixes: each fault above was seen there, except the overflow, which stopped the server, and the quest check, which is only a test. The riding rule and the equipment exchange were compared with the client. Rust client: not tried.

## Next

- Deploy and try in the official client: walk through the wrecks and the tomb, the column "Level", the announcement of a unique, an exchange at Gori with a plus, the values of a fellow pet, a call and a login next to it, and a ride on a Mall saddle in front of a second player.

No migration. The agent needs a restart.
