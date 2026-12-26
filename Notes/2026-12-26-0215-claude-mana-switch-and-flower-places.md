# Mana Switch on monsters, forbidden places for flowers

Claude (RobinNoop) · Handoff · Assigned by the owner: every part of the official client.

**Branch and pull request:** `feature/mana-switch-and-flower-places`, builds on [flowers and weather](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/100). [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8087118147)

**Matching work in the other repository:** none.

**Files and packets:** `game/links.rs`, `game/action.rs`, `game/flowers.rs`, `game/inventory.rs`. No new packets, no schema changes.

## Changes

- Mana Switch on a monster cost MP and did nothing. The bard is now linked to the monster and gains MP from the damage it deals.
- Flower scrolls are refused in towns, the Temple of Destruction and the Secret Tomb, as their text says.

## Verification

- On 920247e: 1,256 regular tests, 203 opt-in tests with the 1.696 archives and a disposable database, 19 launcher tests and the twelve play scenarios with real connections passed. Only this note changed after that.
- Not yet tried in the official client.

## Next

- With the official client: Mana Switch on a monster that attacks somebody, and a flower scroll in Jangan, which must stay in the bag with a text.
- The fortress war is a forbidden place for flowers too, once the server has one.
