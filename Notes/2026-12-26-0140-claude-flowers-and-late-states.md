# Flowers, weather and states for players who arrive later

Claude (RobinNoop) · Handoff · Assigned by the owner: every part of the official client.

**Branch and pull request:** `feature/flowers-and-late-states`, builds on [Charge and the traps](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/99). [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8086187672)

**Matching work in the other repository:** none.

**Files and packets:** `game/flowers.rs` (new), `game/inventory.rs`, `game/visibility.rs`, `game/status.rs`, `game/join.rs`, `comp/status.rs`. `game/weather.rs` (new). Known packets only: `3809`, `3057`, `30D2`, `B0BD`, `B072`.

## Changes

- The five flowers had an icon for the planter and no effect. They now work as described in [flowers](../docs/systems/flowers.md).
- Burn, poison, slow and the other states went out only when they changed. A player who came into sight later did not see them. They now follow the spawn.
- After a gate the player's own states were missing until the next change. They are sent again.
- The packet for rain and snow existed and was never sent. See [weather](../docs/systems/weather.md).

## Verification

- On c77d644: 1,254 regular tests, 203 opt-in tests with the 1.696 archives and a disposable database, 19 launcher tests and the twelve play scenarios with real connections passed. Only this note changed after that.
- Not yet seen in the official client.

## Next

- With two official clients: plant each flower in a party, poison a player and let another walk into sight, and wait for rain in Jangan. The upper end of the strength of the rain is unknown.
- Flowers in the fortress war, the Secret Tomb and the Temple are not refused yet.
