# HP and MP recovery on avatar clothes

Claude · Handoff · Assigned by the owner. The avatar options `MATTR_AVATAR_HPRG` and `MATTR_AVATAR_MPRG` raise the passive recovery while worn. Until now they could be granted and did nothing.

**Branch and pull request:** `feature/avatar-recovery`, https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/210 (draft)

**Claim:** https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8167040731

**Takes over:** marshkillz' [claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8084939243) and branch `fix/avatar-recovery-bonuses`, on the owner's word. Both stay untouched.

**Matching work in the other repository:** none

**Files and packets:** `game/alchemy/stones/stats.rs`, tests of stones, avatars and natural recovery, `docs/systems/natural-recovery.md`, `docs/systems/avatar-options.md`. Existing `3057`, no new packets, no migration.

## Changes

- HPRG adds its 25% to `hp_recovery_pct`, MPRG to `mp_recovery_pct`. The tick from the armour option uses them without a change.
- The client settles that 25 is a percentage (`00C66A10`). That it belongs to the passive tick and not to potions is inferred.

## Verification

- Full local check at `56bf7714`: 1860 and 356 tests, all 12 play scenarios and the mall test passed. Not run: two winter boss tests (need a newer Media.pk2), one GM test (needs a prepared character), 7 portal test files (npm packages missing). #208 reached main afterwards. It merges without conflicts, the merged state is untested.
- New tests use the real clothes and options: bag, putting on while hurt, two pieces, armour on top, fresh effects as after a sign-in, taking off, values out of range, no avatar item counts as broken.
- Official client: not tried. Rust client: not tried, no change needed. A real reconnect was not tried.

## Next

A look with the official client, steps in `docs/systems/natural-recovery.md`. The title bonuses with option 644 stay with peperonikiller.
