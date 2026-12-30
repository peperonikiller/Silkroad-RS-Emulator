# From level 1 to the highest level

How many kills, quests and hours a character needs to reach level 140 on this server. Written by `tools/leveling_estimate.py`, so change the tool and not this page.

These are estimates. The experience rules, monsters and quests are those of the server. The kill times are measured with its combat code. The [assumptions](#assumptions) matter most for the hours.

**Check the last ten levels against live iSRO.** The local level table requires 255,015,336,983,235 EXP for 139 to 140. This dominates the results. The model excludes event boosts and other sources outside the listed scenarios.

## Short answer

At the rates of the default configuration (`experience = 1.0`), a lone player needs 444,717,659,591,566 EXP. Kills are ordinary monsters of the own level.

| | Kills | Quests | Hours |
| --- | ---: | ---: | ---: |
| Chinese, monsters only | 9,600,000,000 | 0 | 39,000,000 to 41,000,000 |
| Chinese, every quest without a boss | 9,600,000,000 | 839 | 39,000,000 to 41,000,000 |
| Chinese, also the training missions from level 100 again and again | 891,000,000 | 8,871,732 | 4,400,000 to 4,500,000 |
| European, monsters only | 9,600,000,000 | 0 | 28,000,000 to 33,000,000 |
| European, every quest without a boss | 9,600,000,000 | 828 | 28,000,000 to 33,000,000 |
| European, also the training missions from level 100 again and again | 891,000,000 | 8,871,721 | 3,300,000 to 3,800,000 |

The hours are for the two builds of each race. Kills for quests are part of the kills.

Levels 100 to 140 take 100 percent of all experience.

## Kills and quests by level

| Levels | EXP needed | Kills without quests | Chinese: quests | Chinese: kills with them | European: quests | European: kills with them |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 to 10 | 52,290 | 324 | 2 | 1,000 | 2 | 1,000 |
| 10 to 20 | 716,278 | 1,978 | 4 | 2,000 | 4 | 2,000 |
| 20 to 30 | 3,762,699 | 5,775 | 85 | 2,947 | 81 | 2,979 |
| 30 to 40 | 15,411,436 | 14,130 | 52 | 8,369 | 48 | 8,269 |
| 40 to 50 | 51,161,728 | 30,306 | 33 | 21,917 | 30 | 23,766 |
| 50 to 60 | 156,212,765 | 64,362 | 33 | 51,150 | 33 | 51,150 |
| 60 to 70 | 437,829,528 | 128,249 | 69 | 74,084 | 69 | 74,084 |
| 70 to 80 | 960,078,207 | 212,749 | 32 | 163,514 | 32 | 163,514 |
| 80 to 90 | 1,523,721,652 | 253,013 | 76 | 198,460 | 76 | 198,460 |
| 90 to 100 | 4,909,890,593 | 584,232 | 88 | 536,223 | 88 | 536,223 |
| 100 to 110 | 22,971,424,614 | 2,032,790 | 125 | 1,926,080 | 125 | 1,926,080 |
| 110 to 120 | 73,451,968,594 | 4,796,502 | 95 | 3,854,250 | 95 | 3,854,250 |
| 120 to 130 | 156,639,989,805 | 7,656,985 | 103 | 6,850,435 | 103 | 6,850,435 |
| 130 to 140 | 444,456,537,371,377 | 9,588,860,295 | 42 | 9,588,700,462 | 42 | 9,588,700,462 |
| **All** | 444,717,659,591,566 | 9,604,641,691 | 839 | 9,602,390,893 | 828 | 9,602,392,672 |

Quests are done as soon as the level allows them, and those with a number of times are done that often. Quests of a job, daily quests and quests that hunt a boss are not in these numbers.

## Hours by level and build

With every quest without a boss, 3 seconds between two kills and 5 minutes for each quest.

| Levels | Chinese, blade and shield | Chinese, spear and Force | European, two-hand sword | European, wizard |
| --- | ---: | ---: | ---: | ---: |
| 1 to 10 | 2.1 | 2.3 | 2.0 | 1.8 |
| 10 to 20 | 4.8 | 7.3 | 5.2 | 4.2 |
| 20 to 30 | 13.9 | 15.8 | 14.0 | 13.1 |
| 30 to 40 | 22.8 | 21.9 | 22.9 | 20.7 |
| 40 to 50 | 54 | 50 | 55 | 46 |
| 50 to 60 | 121 | 120 | 115 | 92 |
| 60 to 70 | 178 | 186 | 171 | 137 |
| 70 to 80 | 363 | 383 | 331 | 260 |
| 80 to 90 | 431 | 408 | 377 | 303 |
| 90 to 100 | 1,350 | 1,161 | 1,170 | 947 |
| 100 to 110 | 5,331 | 4,636 | 5,085 | 3,831 |
| 110 to 120 | 10,459 | 9,812 | 9,615 | 7,666 |
| 120 to 130 | 19,545 | 19,480 | 17,017 | 14,179 |
| 130 to 140 | 40,779,531 | 39,256,127 | 33,090,472 | 27,618,071 |
| **All** | 40,817,407 | 39,292,408 | 33,124,453 | 27,645,573 |

| Days to the highest level | Chinese, blade and shield | Chinese, spear and Force | European, two-hand sword | European, wizard |
| --- | ---: | ---: | ---: | ---: |
| 2 hours a day | 20,000,000 | 20,000,000 | 17,000,000 | 14,000,000 |
| 4 hours a day | 10,000,000 | 9,800,000 | 8,300,000 | 6,900,000 |
| 8 hours a day | 5,100,000 | 4,900,000 | 4,100,000 | 3,500,000 |
| Without a break | 1,700,000 | 1,600,000 | 1,400,000 | 1,200,000 |

## What changes the time

Hours for the same four builds, with every quest without a boss unless the line says otherwise.

| | Chinese, blade and shield | Chinese, spear and Force | European, two-hand sword | European, wizard |
| --- | ---: | ---: | ---: | ---: |
| As above, 3 s between two kills | 41,000,000 | 39,000,000 | 33,000,000 | 28,000,000 |
| 1.5 s between two kills | 37,000,000 | 35,000,000 | 29,000,000 | 24,000,000 |
| 6 s between two kills | 49,000,000 | 47,000,000 | 41,000,000 | 36,000,000 |
| Also quests with a boss, without the time for the boss | 41,000,000 | 39,000,000 | 33,000,000 | 28,000,000 |
| Party of 4 that shares experience, everybody kills | 26,000,000 | 25,000,000 | 21,000,000 | 17,000,000 |
| Party of 8 that shares experience, everybody kills | 17,000,000 | 16,000,000 | 14,000,000 | 12,000,000 |
| `experience = 2.0` | 20,000,000 | 20,000,000 | 17,000,000 | 14,000,000 |
| `experience = 5.0` | 8,200,000 | 7,900,000 | 6,600,000 | 5,500,000 |
| `experience = 10.0` | 4,100,000 | 3,900,000 | 3,300,000 | 2,800,000 |
| `experience = 25.0` | 1,600,000 | 1,600,000 | 1,300,000 | 1,100,000 |
| `experience = 50.0` | 820,000 | 790,000 | 660,000 | 550,000 |
| `experience = 100.0` | 410,000 | 390,000 | 330,000 | 280,000 |

The rate multiplies the experience of monsters. The rewards of quests stay the same.

A sharing party gets 20 percent more for each member after the first and splits it. If all eight kill at the same speed, each gets 2.4 times the experience of a lone player.

## Quests that are left out

| Quests | Chinese | European | EXP in one round, up to level 139 |
| --- | ---: | ---: | ---: |
| Daily, can be done every day | 85 | 85 | 34,264,640 |
| With a boss, once | 28 | 28 | 9,638,742,065 |
| With a boss, again and again | 16 | 16 | 100,101,068 |
| For a job | 93 | 91 | 54,129,210 |

The bosses have millions of HP and come back after half an hour to several hours, so these quests are for groups.

## Assumptions

- **Kill times:** [leveling-kill-times.tsv](leveling-kill-times.tsv) names the gear, skills and conditions of each line. Best ordinary gear of the level without upgrades or blue options, no timed buffs, one monster at a time, MP never runs out.
- **Between two kills:** 3 seconds to walk, pick up and drink. This is a guess. The Auto-Hunt of the official client alone waits 1 to 1.5 seconds before it picks something up.
- **Each quest:** 5 minutes to walk and talk. Also a guess.
- **Monsters:** ordinary monsters near the player’s level, weighted by spawn count. This includes Jupiter and the Ice and Fire Temples. Champions and giants give more for more HP, so they change the number of kills more than the time.
- **Masteries** are kept at the level. With lower masteries monsters give less EXP and more SP.
- **Not counted:** deaths (2 percent of the level each), rest, wars and trade, premium bonuses, upgraded gear, buffs of others, attacks on several monsters.

Upgraded gear, area attacks and buffs make it faster, and deaths, crowded places and breaks make it slower. Real players can end up at half or double the hours.

## Write it again

After a change of experience, combat, quests or monsters, from the root of the repository. The tests need `SILKROAD_MEDIA_PK2` and `SILKROAD_DATA_PK2`, and full paths for the files.

```powershell
$env:LEVELING_KILL_TIMES = "$PWD/docs/leveling-kill-times.tsv"
$env:LEVELING_QUESTS = "$PWD/docs/leveling-quests.tsv"
cargo test --locked -p silkroad-agent --bin silkroad-agent leveling -- --ignored
cargo test --locked -p silkroad-agent --bin silkroad-agent the_quests_for_the_levelling_estimate -- --ignored
python tools/leveling_estimate.py PATH_TO_TEXTDATA --write
```
