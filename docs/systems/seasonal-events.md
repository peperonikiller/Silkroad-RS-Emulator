# Seasonal events on Rusty

Open Admin → Seasonal Event Manager. Enter dates in Chicago time (America/Chicago), regardless of browser location. The scheduler rejects skipped spring times and uses the first occurrence of a repeated fall time. The game checks UTC instants. The start is inclusive and the end is exclusive. The three So-Ok events ship disabled. Saving changes while another admin is editing requires the second admin to reload. Changes take effect on the next agent poll. Check the status line after saving. Public Events lists enabled current and upcoming events.

The website writes seasonal.json beside smc-settings.json. The agent validates the full plan against its own allowlist and loaded data. Keep seasonal-progress.json private and back it up with the database. It contains the persisted gauge, active boost deadline, remaining bosses, winner credit totals and Lucky Box expiry. Do not copy either runtime file into Git. A change of winter start creates a new round. An earned boost runs for its full hour and earned credits survive the change. One authoritative agent owns progress for this shard.

## Balloon Carnival

The [balloon event](balloon-event.md) follows its existing daily schedule until an admin takes control in the manager. Set a start and end and enable Carnival to open one window. To run through Sunday, set the end to Monday at 00:00. A paused or expired window stays closed across restarts until rescheduled. The game system switch and configured rewards still apply.

Closing stops new balloons, rubber drops and exchanges. Players may finish balloons they already summoned. Jooa's hourly giveaway and claim limits still apply while the event is open.

## Freezing Winter

- Hunt Snow Slaves in outdoor fields and the public Qin-Shi tomb. The official B2 recording shows five HP and one damage per landed hit. Other public tomb floors use the same rule. Private instances and arenas stay excluded. So-Ok gives one weighted prize for ten Snowflakes and requires one free slot. Only a committed exchange adds ten to the shared gauge. The public Events page and admin show progress. The game client receives mission 30001 on 0x34F2 after loading, at a round change and on changed five-minute samples. The character census sets the default goal. The official formula remains unconfirmed.
- In Seasonal Event Manager → Freezing Winter, set **Snowflake goal** to a server-wide total in multiples of 10 (up to 2,147,483,640). Saving applies to the current round, including after restart. Collected flakes carry over. Lowering the target can trigger a wave immediately and queue further waves if enough flakes remain. Set zero to return to a fresh census. Existing schedules default to zero.
- The automatic target is 1,000 Snowflakes per character on the shard, sampled at the start of each round. Include offline characters and occupied slots still awaiting deletion. Exclude expired deletions and other shards. Missing or zero census never triggers a free boost.
- All eligible monster kill EXP and skill EXP rates are multiplied by 1.20 for 60 minutes, before rounding and party sharing. A new threshold refreshes the hour without stacking percentages. Players need not contribute or be present at activation.
- Each threshold calls three White Knights. Additional waves wait if a fight is in progress. After five clears, three Knights and the Winter Princess appear together. Local field anchors are 6417/895, 4978/306, 4253/-33 and 4920/306 for the Princess. Nearby ground is checked against navigation data. The default is level 140 using the Global 1.697 character and skill assignments delivered via Rusty 1.705.
- The credited player for each boss gets one server-side cleaning credit. Use Hand the lamp at So-Ok with one Dirty Lamp (41436) and an empty slot. The inventory checkout counts the spend in character_event_claims and delivers one non-tradable Genie's Lamp (41440). This is a Rusty rule. No separate Magic Lamp Cleaner inventory item was verified. The older premium Magic Lamp draw is a different system.

## Lucky Boxes and Event Letters

Both use normal monster kills. At So-Ok trade the configured box quantity or every letter of the configured word. Repeated letters cost repeated items. The pack supplies T, H, A, N, K, S. The preset is THANKS. Scheduled Lucky Box expiry clears unspent boxes from character bags including on the next login. Permanent rewards stay. Allow the scheduled end to run for cleanup.

## Evidence and testing

The [winter exchange](https://www.youtube.com/watch?v=av1i1Ji6XO4&t=43s) and [White Knight mission](https://www.youtube.com/watch?v=QGseDIK9U08) inform the flow. Rates, prize weights, positions, boss loot counts and spawn cadence are local choices. The packs establish identifiers and client text, not server probabilities. The level 140 Princess references the lower tier attacks in the source data.

Run node --test tools/smc/seasons.test.mjs. Run the agent events tests with SILKROAD_MEDIA_PK2 pointing to a separate updated pack and SILKROAD_TEST_DATABASE_URL pointing to disposable PostgreSQL. Include the ignored full_schedule_winter_bosses_and_so_ok and party_kill_rewards_follow_the_contributor_at_the_range_boundary tests separately. On a test shard, check all So-Ok menu choices, a failed trade with no free slot, successful exchange and reconnect, then verify a non-contributor's gain during and after the boost. Keep events disabled on the public shard until scheduled.
