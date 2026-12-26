# Academy and Honor on a local test server

[Native Academy commands and rules](systems/academy.md) apply to both clients. The guardian is role 0, the assistants are role 1 and the apprentices are role 2. The only roster is `local_academy_member`. The server handles applications, chat, membership, waiting periods, fees and graduation through the same 1.696 handlers.

## Setup

Apply migrations through `20261230130000_academy_honor.sql` before starting the updated agent. The migration adds recorded enrollment levels to existing seats and creates a graduation ledger with pending XP and Honor balances. Existing seats have unknown enrollment levels and award no retroactive Honor. Use a fresh disposable database if you previously tested the unmerged, separate Academy schema. Its two prototype migrations were never part of main.

On a loopback test agent enable the Academy system and set `SILKROAD_LOCAL_ACADEMY=1` to enable the local graduation XP and the optional Rust panel. Start the paired Rust client with `--local-academy` on the Local profile. Keep both test flags off public shards. The basic 1.696 Academy system remains available without the test flags.

## Membership and rewards

Select a storage keeper at level 60 or above and confirm the 100,000 gold fee. Publish an apprentice or assistant listing and accept the application as guardian. Only online guardians with an active listing appear in matching. A guardian can pause recruitment and disband subject to the native waiting periods.

At level 40 an apprentice can graduate. A guardian can force graduation from 41. Entry below level 30 awards the guardian 40 minus the entry level and each current assistant one tenth rounded down. Later entries earn zero Honor. Assistants graduate at 60 without another apprentice award. The one-time XP and Honor amounts are local rules.

## Local graduation XP

An apprentice earns 2,000,000 XP once on successful graduation. This local approximation is based on [historical community descriptions](https://www.silkroadonline.de/archiv/archiv/mitarbeiterbereich/30312-akademie-system/). It is independent of hunting buffs and the optional evaluation. Existing graduates receive no back payment.

The transaction creating the graduation and Honor rows also records pending XP. The live agent uses the normal experience and level-up path. A progression save clears the pending amount only if it includes that reward. On a disconnect before saving, the next local world entry applies the pending amount before the character snapshot. Test with an apprentice at level 40 and zero XP. Compare the recorded XP and Honor after logout and a second login. The pending amount must be zero after a successful save.

## Wire compatibility

Both clients use the native mutation packets, including 7475 for graduation and 747E with 347F for guardian approval. The roster and changes still use 3C81 and 3C80. The optional Rust panel requests a read-only view of the same seats, entry levels, online listings, graduation counts and earned Honor with 7F72 (one page byte). Only the requester receives BF72. This view cannot change membership. The prototype operation packet is retired. Use paired builds.

## Verification

Run the locked agent suite with `SILKROAD_TEST_DATABASE_URL` set to a disposable database and include the ignored `game::academy` tests. Run the `academy_xp` integration test with `ACADEMY_TEST_DATABASE_URL` pointing to that same database. Test a pupil enrolled at level 10, graduate at 40, and check 30 guardian Honor, 3 per assistant and 2,000,000 XP. Reconnect, retry and confirm the totals do not change. Repeat with the clients in opposite roles.

## Disposable Guardian rank test

Enable both SILKROAD_LOCAL_ACADEMY=1 and SILKROAD_LOCAL_HONOR_TEST=1 on a loopback test agent before starting it. Use an existing disposable guardian and sign in after founding the academy. In the agent working directory create configs/local-honor-test.txt with whitespace-separated unsigned integers. The first three values are guardian character ID, academy ID and simulated evaluation score. Each additional value represents another guardian's evaluation score. Only the signed-in guardian matching both IDs in the server roster qualifies. Scores must exceed 10. Ties favor other guardians for this test. The agent checks once per second. Remove the file to clear test buffs. Keep this file outside source control.

Use 50 opponents with distinct scores from 11 through 61 excluding the test score. Scores 11, 12, 32, 47 and 57 produce ranks 51, 50, 30, 15 and 5. The four cumulative skills use the 1.696 identifiers and existing timed buff messages. Bronze (20160) multiplies attack rating by 1.10. Silver (20161) provides 20% run speed subject to the normal strongest-speed rule. Gold (20162) increases ordinary outgoing physical and magical hits by 5% and reduces incoming hits by 5%. King (20163) multiplies the Berserk charge chance by 1.20. These are local interpretations. Damage rounds down and each icon has a renewable 24-hour test duration. While the fixture is on, it replaces the [daily ranking](systems/academy.md#ranking) as the source of these buffs. It does not edit earned Honor. It does not award hunting XP.
