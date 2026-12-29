# Names with letters outside ASCII

Claude (RobinNoop) · Handoff · Official-client compatibility, assigned by the owner. A request with a typed name gets its answer in every code page.

**Branch and pull request:** `fix/typed-names`, https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/221

**Claim:** https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8175395657

**Matching work in the other repository:** none. The layouts stay, and so do the public string fields that the Rust client uses.

**Files and packets:** new `crates/silkroad-protocol/src/typed_text.rs`, reading only of the requests listed in `docs/systems/renaming.md`, their uses in `silkroad-agent`, and the text length in `game/academy/requests.rs`.

## Changes

- **Cause:** the 1.696 client writes typed names in the code page of the player's system (`00822E80`). The server read them as UTF-8. One letter such as "ö" made the packet unreadable, the server dropped it, and the client got no answer.
- **Now:** unreadable bytes become U+FFFD. The usual checks then refuse the name, or find nobody with it. The alias of a job and the renaming scrolls already worked this way, and now share the type.
- The recruiting text of an academy may have 50 letters. The server counted bytes, so a text in another script was refused at half the length or less.
- **Not changed:** the title of a party listing still takes ASCII only, with an answer. How the client reads that text back is not settled.

## Verification

- Full check on `d998742d`: all that ran passed, 1896 and 362 tests, 12 play scenarios and the mall test. Not run, because files or packages are missing here: two winter boss tests, the GM slot test and seven portal test files.
- **Pending:** the official client. Nothing was tried live.

## Next

- In the client, on a system whose code page has the letter: name a pet, invite a guild member and add a friend with "ö" in the name. Each must show a text.
- The agent has to be restarted with this revision. No migration.
