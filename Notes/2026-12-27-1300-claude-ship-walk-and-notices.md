# Walking in the Forgotten World and lost announcements

Claude · In progress · Found while playing main `85aeafb` in the official client, assigned by RobinNoop.

**Branch:** `fix/ship-walk-and-notices`

**Claim:** [Contributor board](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8126924018)

**Matching work in the other repository:** none. The Rust client registers `300C` through the shared crate with the next server revision. `CallRow::entries_left` is now `level`, the Rust client does not use it.

**Files and packets:** `agent/system.rs`, `game/instance`, `game/item_exchange/equipment.rs`, `net/registry.rs`, `silkroad-protocol/{world,dungeon}.rs`, `300C`, `B519`

## Changes

- In a copy the server ignored each click whose target lay in another map square. Nobody could leave the first square of the wrecks, of Togui Village or of the Pharaoh's Tomb. Now the whole map of the copy is open.
- `300C` had no encoder in the registry since the first import. The server dropped the announcements of uniques, the warnings before a dungeon closes, and the news of the tomb and the temple. A new test checks that every server message has an encoder.
- The summon window has a column "Level". The server sent the entries left there.
- The equipment exchange takes items with a plus and keeps it. The client never refused them, only the server did.
- A broken row with more than 6,553 strength or intelligence stopped a debug build of the server. It counts without an overflow now.
