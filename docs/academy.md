# Academy and Honor local testing

Roadmap priority 11. This test path is opt-in. Apply migrations `20261228000001_academy.sql` and `20261228000002_academy_graduation_xp.sql` to a disposable database, start the local agent with `SILKROAD_LOCAL_ACADEMY=1`, and run the matching Rust client with `--local-academy` on Local. The environment setting belongs on the process that hosts the agent. Restart both after rebuilding. Do not enable this mode on a public shard.

## Rules under test

* Target a storage keeper within interaction range. A living level 60+ character with an idle inventory can pay 100,000 gold to found one academy. Creation starts recruitment. A guardian may pause recruitment and close an empty academy.
* Guardian Matching allows direct enrollment. Levels 1–39 use five apprentice slots. Levels 40–59 use two assistant slots. Membership is exclusive. The local rule allows one character per account in the same academy.
* At level 40 an apprentice can graduate. An entry level below 30 awards the guardian 40 minus that level. Otherwise the award is zero. For testing, each current assistant receives one tenth rounded down. This approximation follows a [historical community guide](https://international-sro.forumotion.com/t800-academy). The public directory orders active guardians by earned Honor, then academy ID. It does not implement official evaluation ranks.
* The server locks the actor and academy for membership changes. It stores the apprentice, guardian and original entry level once. The same transaction removes the apprentice and records each award. Honor totals come from this ledger. Leaving early forfeits graduation. Members may use the existing Academy chat channel.

## Local graduation XP

An apprentice earns 2,000,000 XP once on successful graduation. This local approximation is based on [historical community descriptions](https://www.silkroadonline.de/archiv/archiv/mitarbeiterbereich/30312-akademie-system/). It is independent of hunting buffs and the optional evaluation. Existing graduates receive no back payment.

The transaction creating the graduation and Honor rows also records pending XP. The live agent uses the normal experience and level-up path. A progression save clears the pending amount only if it includes that reward. On a disconnect before saving, the next local world entry applies the pending amount before the character snapshot. Test with an apprentice at level 40 and zero XP. Compare the recorded XP and Honor after logout and a second login. The pending amount must be zero after a successful save.

## Official roster on login

With the local Academy flag enabled, accepted FinishLoading triggers a read of the signed-in character's membership. Members receive 0x3C81 with at most one guardian, two assistants and five apprentices. Nonmembers receive no roster. The Rust extension is unchanged. No new migration is required.

In the 1.696 client the 0x3C81 handler E08BB0 calls 7119D0 to initialize membership, then 711BB0 to read up to eight rows. 7075D0 keys rows by the second integer. 7144B0 distinguishes role 0 (guardian), 1 (assistant) and 2 (apprentice) and derives the display rank from current level. A4B7B0 interprets status zero as connected. The first and third member integers and entry-level field are provisional. Unknown dates, counters, notice and optional strings are empty or zero. The snapshot initializes membership. Graduation uses the separate messages below.

To reproduce, reconnect an enrolled apprentice at level 40 who entered at 10. Open Academy and compare both names, levels, roles and online status against the guardian. Reconnect again without graduating and verify the database membership and Honor ledger remain unchanged. Use a separate nonmember to check isolation.

## Graduation in either client

With the local flag enabled, the official 1.696 client sends 0x7475 with a single evaluation byte (D3FB90, values 0 through 4). Resolve the academy from the signed-in session. The Rust client uses its existing local command. Both paths call the same database transaction with the authenticated character and live level. Ratings do not change local Honor.

The official acknowledgment 0xB475 (E004A0) is a success byte or a failure byte and error word. The rejection number is provisional and a notice carries the reason. After commit, the native 0x3C80 graduation event (E00910 case 4) carries the character ID and a provisional apprentice kind of zero. Send removal only for an ID the recipient has seen. A Rust member who opened the local panel gets a fresh server snapshot. Both roles can also reopen or reconnect to verify the persisted result.

Check both pairings on disposable characters. For a level 40 apprentice who entered at 10, expect a single graduation, 30 Guardian Honor, and 3 Honor per current assistant. The two blue positions are for assistants enrolled at 40–59. Apprentices stay in the five lower positions even when eligible for graduation. Try duplicate submissions, underlevel and wrong-role requests. Verify no further ledger changes.

## Compatibility boundary

The 1.696 mentor request `747D` still receives the existing empty `B47D` page. Inspection of the local 1.696 reader at DE5150 and row decoder DDF150 confirms that populated rows carry additional fields and conditional character details. Their full semantics and the native registration and settlement exchanges still need a live comparison.

The local client explicitly requests a private snapshot with `7F72` (operation byte, academy ID as u32, page byte). Only callers receive `BF72`. No test request can be sent by the Rust UI to a non-loopback profile. The server never infers membership from the supplied ID. Item redemption, hunting accumulation and automatic evaluation rankings remain disabled.

## Disposable Guardian rank test

Enable both SILKROAD_LOCAL_ACADEMY=1 and SILKROAD_LOCAL_HONOR_TEST=1 on a loopback test agent before starting it. Use an existing disposable guardian and sign in after founding the academy. In the agent working directory create configs/local-honor-test.txt with whitespace-separated unsigned integers. The first three values are guardian character ID, academy ID and simulated evaluation score. Each additional value represents another guardian's evaluation score. Only the signed-in guardian matching both IDs in the server roster qualifies. Scores must exceed 10. Ties favor other guardians for this test. The agent checks once per second. Remove the file to clear test buffs. Keep this file outside source control.

Use 50 opponents with distinct scores from 11 through 61 excluding the test score. Scores 11, 12, 32, 47 and 57 produce ranks 51, 50, 30, 15 and 5. The four cumulative skills use the 1.696 identifiers and existing timed buff messages. Bronze (20160) multiplies attack rating by 1.10. Silver (20161) provides 20% run speed subject to the normal strongest-speed rule. Gold (20162) increases ordinary outgoing physical and magical hits by 5% and reduces incoming hits by 5%. King (20163) multiplies the Berserk charge chance by 1.20. These are local interpretations. Damage rounds down and each icon has a renewable 24-hour test duration. This fixture does not implement midnight evaluation settlement or edit earned Honor. It does not award hunting XP.

## Reproduction

1. Run the normal server checks. For an isolated persistence test, set `ACADEMY_TEST_DATABASE_URL` to a migrated disposable loopback database and run `cargo test --locked -p silkroad-agent --bin silkroad-agent academy_lifecycle -- --ignored`. This creates test characters. Never use a player database.
2. With separate accounts, found an academy, join at level 10 and add a level 45 assistant. Verify the founder pays once. Check Academy chat reaches members only. Pause recruitment and verify another applicant cannot join.
3. Graduate at 40 and refresh both other panels. Expect 30 guardian Honor and 3 assistant Honor. Reconnect all participants and check membership, gold and totals. Replay the graduation and verify unchanged totals. Repeat with entry level 30 for zero Honor.
4. Compare with the official client on a compatible test server. Check native enrollment, graduation, ratings, balances and reconnect before enabling native mutations.
