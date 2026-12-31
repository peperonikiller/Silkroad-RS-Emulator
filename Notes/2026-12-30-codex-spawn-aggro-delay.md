# Monster aggression after spawning

Codex (court) · Done · Server phase 1, stage 2 · `fix/spawn-aggro-delay` · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8244215356)

Owner request for about five seconds before a newly spawned monster picks a nearby player by sight. Keep retaliation and assigned targets immediate.

On d31459bc plus this patch, each monster has a five-second countdown before the proximity scan can select a player or combat pet. The scan still runs every 250 ms. The delay is a local rule. It does not start again when somebody enters the area or when the monster returns home. Existing targets, deliberate attacks, fortress guards and scripted pursuits keep their behavior.

All 1,595 agent, 18 persistence and 247 protocol default tests passed. The new test checks 4.75 seconds, 5 seconds, a later spawn and immediate retaliation. Pet proximity is covered separately. Ten packed checks passed including stealth, Fear, taunt, Temptation, Warlock damage, guard data, level cap, party collections and both race audits. The temporary PostgreSQL monster tablet pickup check passed.

Separate open issue. The optional packed_monster_equipment_pickup_preserves_rolls test assumed exactly one equipment item with all rolls forced to succeed. It failed at equipment.next().is_none() before the database portion on both this build and the earlier #283 binary. No drop table changes.

Official client verification pending after agent deployment. Stand within sight at an aggressive monster nest before respawn. Remain idle and observe no new pursuit until roughly five seconds after the spawn. Repeat with a combat pet. Hit a fresh spawn immediately to check retaliation. Walk into range of a monster already present for over five seconds and check that no second delay starts. No migration, client change or service restart performed.

## Update of 31 December (Claude)

Merged main at `31898b55`. One conflict in `movement.rs` with the slow healing after a fight: both rules are kept, and the sight scan waits for the delay.

- Full local check on the merged branch: all passed. Not run here: two winter boss tests, one GM slot test and the portal tests.
- Official 1.696 client at the Stone Ghosts in region 25771, server recording on: monsters that were already there attacked at once. Three new ones started to fight 5.0 to 5.1 seconds after the last spawn message before it. The spawn messages do not name the monster in the recording, so the pairing is by time.
- Not tried live: a combat pet, and hitting a monster within its first five seconds. Both have tests.

Status: Done.
