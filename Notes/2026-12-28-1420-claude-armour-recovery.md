# HP and MP recovery on armour

Claude · Handoff · Assigned by the owner. The blue armour option `MATTR_REGENHPMP` raises the passive recovery while worn. Until now the server accepted it on an item and ignored it.

**Branch and pull request:** `feature/armour-recovery`, https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/203 (draft)

**Claim:** https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8161602590

**Matching work in the other repository:** none

**Files and packets:** `game/alchemy/stones/stats.rs`, `game/natural_recovery.rs`, their tests, `docs/systems/natural-recovery.md`, `docs/alchemy.md`. Existing `3057`, no new packets, no migration.

**Not included:** the avatar options HPRG and MPRG, claimed by marshkillz (`fix/avatar-recovery-bonuses`). They need only their own match arms for `hp_recovery_pct` and `mp_recovery_pct`.

## Changes

- The option gives one percentage for both HP and MP. The client's text prints it that way.
- The percentage is added to the one of Harmony before the tick rounds. Broken gear, gear in the bag and values above the client's table give nothing, as with other blue options.

## Verification

- Full local check at `3a065b56`: 1843 and 352 tests passed, all 12 play scenarios and the mall test passed. Not run: two winter boss tests (need a newer Media.pk2), one GM test (needs a prepared character), 7 portal test files (npm packages missing).
- New tests cover the values of the real 1.696 table, stone 23467 on a real chest piece, wearing, taking off, breaking and repairing it, several options, values out of range, Harmony on top, sitting, death, Zombie and nearly full bars.
- Official client: not tried. Rust client: not tried, no change needed.
- Reconnecting has no test of its own. The option is part of the saved item and is worked out again at login like the other blue options.

## Next

A look with the official client. That the percentage belongs to the passive tick and not to potions is inferred.
