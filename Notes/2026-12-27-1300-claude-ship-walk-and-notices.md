# Walking in the Forgotten World, lost announcements and fellow pets

Claude · In progress · Found while playing main `85aeafb` in the official client, assigned by RobinNoop.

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
