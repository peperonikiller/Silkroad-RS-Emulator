# Pets stay out during a fight

Claude (RobinNoop) · In progress · Official-client compatibility, assigned by the owner. A pet, horse or transport cannot be sent away during a fight or by a dead owner.

**Branch and pull request:** `fix/pet-dismissal-in-fight`

**Claim:** https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8175395193

**Matching work in the other repository:** none. The answers already exist.

**Files and packets:** `silkroad-agent/src/game/companions/{manage,mod}.rs` and tests, `game/mounts.rs`, `docs/systems/companions.md`. `B116` and `B0C6` carry two more reasons.

## Changes

- For 20 seconds after the last blow that the owner gave or took, the answer is `440D`, "Cannot restore a pet during battle." (`00CD7B53`). The client reads `B116` and `B0C6` from the same list (`00CD6ED0`).
- A dead owner gets `4411`, "You cannot summon/unsummon when your character is dead." (`00CD7C93`).
- **Local choices:** the 20 seconds, which are the time that already applies to summoning, and that the dismiss button of a horse counts too. Getting off a horse, leaving a siege vehicle, death and signing out work as before.

## Verification

- The tests for each change are in the branch. The full check is still running.
- **Pending:** the official client. Nothing was tried live.

## Next

- In the client: fight a monster, then use the dismiss button of a pet, a transport and a horse at once and again after 20 seconds. Get off the horse during the wait.
- The agent has to be restarted with this revision. No migration.
