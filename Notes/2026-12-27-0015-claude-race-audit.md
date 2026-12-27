# Audit of quests, equipment and levelling speed for both races

Claude · Handoff · Owner assignment, server verification stage. Prove that every quest and all equipment work for Chinese and European characters, and measure kill times for the levelling estimate.

**Claim:** [Contributor board](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8112068097)

**Branch and pull request:** `test/race-audit`. It includes `feature/roc-key`, `feature/faster-auto-hunt` and `feature/egypt-temple`, so that the audit covers their quests

**Matching work in the other repository:** none

**Files and packets:** `tools/leveling_estimate.py`, `docs/leveling-estimate.md`, `docs/leveling-quests.tsv`, new tests `race_quest_tests.rs`, `race_gear_tests.rs`, `leveling_tests.rs` and `docs/leveling-kill-times.tsv`. No packet changes.

## Results

No fault of the server was found in the quests or the equipment, so no rule changed. The tests below collect all faults in one table, and it is empty for both races.

| Quests | Chinese | European |
| --- | ---: | ---: |
| Offered to the race and finished | 722 | 711 |
| Refused, as they are for the other race | 181 | 192 |
| Runs from offer to reward (job quests in both modes) | 754 | 743 |
| Gifts of the Goods Suppliers taken, by gender | 160 | 224 |
| Faults | 0 | 0 |

Each quest runs through the quest systems with a fake database: offer at every giver, refusal below the level, without the earlier quest or without the job, progress with ordinary, champion, giant and elite monsters alone and as party monsters, one turn-in, one reward. EXP, SP, gold and items are compared with the reward tables or the reward text of the client. People and monsters have a place on the ground of the client map. Each chain can be finished by the race.

| Equipment up to level 110 | Chinese | European |
| --- | ---: | ---: |
| Normal pieces | 1611 | 1727 |
| Seal of Star, Moon, Sun | 4086 | 4379 |
| Other rare pieces | 126 | 134 |
| Set pieces | 90 | 98 |
| Weapons with basic attack, skill and other hand | 625 | 1125 |
| Faults | 0 | 0 |

Also checked: 612 pairs of armour kinds, 60 sets by race and gender, 4308 shop offers (degrees 1 to 11 for every kind of both races), and that no item exchange crosses the races.

Known and intended by the client data: sets 1 to 12 and the single weapons and shields of sets 39 to 42 name no effect. The storage keepers sell the honour goods of both races. A gift set of a Goods Supplier also holds pieces for the levels up to the next gift, so not every piece fits at once.

**Levelling:** [leveling-estimate.md](../docs/leveling-estimate.md) has the kills, quests and hours to level 110 by race and build. It comes from `tools/leveling_estimate.py`.

The kill times are in [leveling-kill-times.tsv](../docs/leveling-kill-times.tsv). Walking, looting, resting and drinking are not included, which makes real levelling slower. Timed buffs, better gear, parties and area attacks on several monsters are not included either, which makes it faster. The last column names the assumptions. The Chinese spear build at level 20 takes more damage in one kill than it has HP, so it needs potions there.

## Verification

- `race:: race_gear no_exchange_leads leveling_tests` with the real archives: 13 passed, 0 failed, 21 seconds together.
- Whole server suite with the real archives: 1268 passed, 80 failed. 75 need a database, which was not there. The other five:
  - `the_shipped_gates_lead_into_their_fortress`, `a_full_bag_changes_nothing`, `giving_up_takes_every_item_back` and `the_way_into_the_arena_needs_room_for_the_kit` also fail in an earlier whole run of another branch. The three quest tests pass when run with their own module.
  - `boosters::tests::the_item_data_names_the_effect` fails in the whole run and passes with its own module. It expects that premium ticket 10130 is unknown, but `effects` finds it once another test has loaded the ticket list.
- `silkroad-protocol`: 211 passed. `cargo check --locked --all-targets`: no errors.
- Official client: not run. Rust client: not run.

## Next

The tests do not show menus, texts, animations, walking to the place or the network messages in the official client, nor a real database. The 342 quests without a rule and 556 to 558, which wait for a place for Haroeris, are not part of this, see [npc-quests.md](../docs/npc-quests.md). No migration or restart is needed. To write the kill times again, see the head of `silkroad-agent/src/agent/leveling_tests.rs`.
