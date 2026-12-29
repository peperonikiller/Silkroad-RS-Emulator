# Portal training and character controls

Codex (Pep) · Handoff · Owner assignment · [Claim on #54](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8183696457)

**Branch** feature/portal-training from aeee918a, included in the combined fountain release. Server and portal only.
**Files** tools/smc/community, local-agent, silkroad-agent login, management/admin/training, population/queue, comp/skill, boosters, macro_settings/hunt and full_schedule. No new game packets. Separate from 7202/7203 withdrawal work.

## Changes

Organized the contributor board and reviewed documented issues. See docs/web-hunting.md for portal instructions. Offline character changes check account ownership, session state, version, points and game eligibility. Learning updates saved web skill ranks. Any account can save map centers. PLUS starts use a return scroll and walk without shop transactions or paid town shortcuts. Automatic stat spending requires opt-in.

## Verification

Stage 2 on isolated PostgreSQL and 1.696 packs. Agent tests 1,486 passed, 361 ignored in the default run. Five additional checks passed separately covering schedule initialization, supply, town exit, dungeon centers and portal_training_round_trip. The latter needs a fresh migrated portal_training_test on loopback with PORTAL_TEST_URL and local packs. Verified mastery and skill purchase, saved rotation promotion, PLUS rejection and admission, one scroll spent, arrival outside Jangan, automatic points, stop and account release. Community and local-agent tests 38 passed. Browser fixtures passed desktop and 390 px.

## Next

Stage 3 pending. With an isolated official client, check skill ranks, SP and stats on reconnect after web spending and a stopped offline run. Retest a long route end to end after a planning timeout in the initial long trip. Test public floor transitions in a full hunt. No Rust client work, deployment or migration. Activation needs a paired agent restart and website reload.

## Combined release

Owner assigned. Server [PR #225](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/225) on aeee918a, stage 2. Combined suite passed 1,490 tests plus 11 separate pack and database tests, 35 web checks and desktop and mobile browser fixtures. The spawn test verifies the plaza heading. Official visual and reconnect checks remain open. Deploy the paired agent and website with the existing 1.710 data.
