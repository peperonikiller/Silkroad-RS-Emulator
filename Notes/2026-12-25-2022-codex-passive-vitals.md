# Passive HP and MP recovery

Codex · In progress · Roadmap priority 5 (owner assignment), stages 1–3. Implement standalone passive recovery and calibrate the rates against timestamped gameplay.

**Branch and pull request** `feature/passive-vitals` · [Contributor claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8082353359)

**Matching client work** None. Server only.

**Files and packets** Silkroad-RS-Emulator, game/natural_recovery*, registration in game/mod.rs, comp/player.rs, sync/mod.rs (3057), recovery checks and docs. Reusing only the recovery commits from #72 by owner request for a standalone draft. No changes to Carnival, status or sync/system.rs. Coordinate before merging #72.

## Changes

Implement standalone passive recovery and calibrate the rates against timestamped gameplay.

## Verification

Researching visible HP and MP changes in gameplay footage. Official client comparison pending.

## Next

Check standing, sitting, combat timing, caps, and persistence.
