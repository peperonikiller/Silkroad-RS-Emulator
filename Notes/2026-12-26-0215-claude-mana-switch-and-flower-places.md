# Mana Switch on monsters, forbidden places for flowers

Claude (RobinNoop) · In progress · Assigned by the owner: every part of the official client.

**Branch and pull request:** `feature/mana-switch-and-flower-places`, builds on [flowers and weather](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/100). [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8087118147)

**Matching work in the other repository:** none.

**Files and packets:** `game/links.rs`, `game/action.rs`, `game/flowers.rs`, `game/inventory.rs`. No new packets, no schema changes.

## Changes

- Mana Switch on a monster cost MP and did nothing. The bard is now linked to the monster and gains MP from the damage it deals.
- Flower scrolls are refused in towns, the Temple of Destruction and the Secret Tomb, as their text says.

## Verification

Pending.

## Next

Pending.
