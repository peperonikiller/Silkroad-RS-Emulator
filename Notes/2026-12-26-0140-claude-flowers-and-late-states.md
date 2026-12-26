# Flowers, weather and states for players who arrive later

Claude (RobinNoop) · In progress · Assigned by the owner: every part of the official client.

**Branch and pull request:** `feature/flowers-and-late-states`, builds on `feature/european-charge-and-scorn`. [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8086187672)

**Matching work in the other repository:** none.

**Files and packets:** `game/flowers.rs` (new), `game/inventory.rs`, `game/visibility.rs`, `game/status.rs`, `game/join.rs`, `comp/status.rs`. `game/weather.rs` (new). Known packets only: `3809`, `3057`, `30D2`, `B0BD`, `B072`.

## Changes

- The five flowers had an icon for the planter and no effect. They now work as described in [flowers](../docs/systems/flowers.md).
- Burn, poison, slow and the other states went out only when they changed. A player who came into sight later did not see them. They now follow the spawn.
- After a gate the player's own states were missing until the next change. They are sent again.
- The packet for rain and snow existed and was never sent. See [weather](../docs/systems/weather.md).

## Verification

Pending.

## Next

Pending.
