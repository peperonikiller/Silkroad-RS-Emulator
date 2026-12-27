# From level 1 to the highest level

How many kills, quests and hours a character needs to reach level 110 on this server. Written by `tools/leveling_estimate.py`, so change the tool and not this page.

These are estimates. The experience rules, monsters and quests are those of the server. The kill times are measured with its combat code, not in the official client. The [assumptions](#assumptions) matter most for the hours.

## Short answer

At the rates of the default configuration (`experience = 1.0`), a lone player needs 31,030,261,790 EXP. Kills are ordinary monsters of the own level.

| | Kills | Quests | Hours |
| --- | ---: | ---: | ---: |
| Chinese, monsters only | 3,330,000 | 0 | 7,800 to 8,700 |
| Chinese, every quest without a boss | 3,030,000 | 545 | 7,200 to 8,000 |
| Chinese, also the training missions from level 100 again and again | 2,160,000 | 4,052 | 5,400 to 5,900 |
| European, monsters only | 3,330,000 | 0 | 6,400 to 8,000 |
| European, every quest without a boss | 3,030,000 | 534 | 5,900 to 7,400 |
| European, also the training missions from level 100 again and again | 2,160,000 | 4,041 | 4,400 to 5,500 |

The hours are for the two builds of each race. Kills for quests are part of the kills.

Levels 100 to 110 take 74 percent of all experience.

## Kills and quests by level

| Levels | EXP needed | Kills without quests | Chinese: quests | Chinese: kills with them | European: quests | European: kills with them |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 to 10 | 52,290 | 324 | 27 | 197 | 29 | 197 |
| 10 to 20 | 716,278 | 1,978 | 26 | 1,218 | 23 | 1,145 |
| 20 to 30 | 3,762,699 | 5,775 | 30 | 3,342 | 27 | 3,490 |
| 30 to 40 | 15,411,436 | 14,130 | 52 | 8,369 | 48 | 8,269 |
| 40 to 50 | 51,161,728 | 30,306 | 32 | 21,917 | 29 | 23,766 |
| 50 to 60 | 156,212,765 | 64,362 | 33 | 51,150 | 33 | 51,150 |
| 60 to 70 | 437,829,528 | 128,249 | 59 | 88,695 | 59 | 88,695 |
| 70 to 80 | 960,078,207 | 212,749 | 30 | 171,269 | 30 | 171,269 |
| 80 to 90 | 1,523,721,652 | 253,013 | 65 | 207,860 | 65 | 207,860 |
| 90 to 100 | 4,909,890,593 | 584,232 | 69 | 545,012 | 69 | 545,012 |
| 100 to 110 | 22,971,424,614 | 2,032,790 | 122 | 1,927,311 | 122 | 1,927,311 |
| **All** | 31,030,261,790 | 3,327,908 | 545 | 3,026,342 | 534 | 3,028,165 |

Quests are done as soon as the level allows them, and those with a number of times are done that often. Quests of a job, daily quests and quests that hunt a boss are not in these numbers.

## Hours by level and build

With every quest without a boss, 3 seconds between two kills and 5 minutes for each quest.

| Levels | Chinese, blade and shield | Chinese, spear and Force | European, two-hand sword | European, wizard |
| --- | ---: | ---: | ---: | ---: |
| 1 to 10 | 2.6 | 2.7 | 2.8 | 2.7 |
| 10 to 20 | 4.8 | 6.3 | 4.6 | 4.0 |
| 20 to 30 | 10.4 | 12.2 | 10.8 | 9.6 |
| 30 to 40 | 22.8 | 22.0 | 23.2 | 20.7 |
| 40 to 50 | 53 | 50 | 55 | 46 |
| 50 to 60 | 120 | 120 | 111 | 93 |
| 60 to 70 | 209 | 218 | 208 | 162 |
| 70 to 80 | 378 | 402 | 372 | 276 |
| 80 to 90 | 467 | 466 | 430 | 345 |
| 90 to 100 | 1,440 | 1,276 | 1,303 | 1,044 |
| 100 to 110 | 5,332 | 4,627 | 4,835 | 3,904 |
| **All** | 8,039 | 7,202 | 7,356 | 5,908 |

| Days to the highest level | Chinese, blade and shield | Chinese, spear and Force | European, two-hand sword | European, wizard |
| --- | ---: | ---: | ---: | ---: |
| 2 hours a day | 4,000 | 3,600 | 3,700 | 3,000 |
| 4 hours a day | 2,000 | 1,800 | 1,800 | 1,500 |
| 8 hours a day | 1,000 | 900 | 920 | 740 |
| Without a break | 330 | 300 | 310 | 250 |

## What changes the time

Hours for the same four builds, with every quest without a boss unless the line says otherwise.

| | Chinese, blade and shield | Chinese, spear and Force | European, two-hand sword | European, wizard |
| --- | ---: | ---: | ---: | ---: |
| As above, 3 s between two kills | 8,000 | 7,200 | 7,400 | 5,900 |
| 1.5 s between two kills | 6,800 | 5,900 | 6,100 | 4,600 |
| 6 s between two kills | 11,000 | 9,700 | 9,900 | 8,400 |
| Also quests with a boss, without the time for the boss | 7,900 | 7,000 | 7,200 | 5,800 |
| Party of 4 that shares experience, everybody kills | 5,000 | 4,500 | 4,600 | 3,700 |
| Party of 8 that shares experience, everybody kills | 3,400 | 3,000 | 3,100 | 2,500 |
| `experience = 2.0` | 4,000 | 3,600 | 3,700 | 3,000 |
| `experience = 5.0` | 1,600 | 1,500 | 1,500 | 1,200 |
| `experience = 10.0` | 850 | 770 | 780 | 630 |
| `experience = 25.0` | 370 | 340 | 340 | 280 |
| `experience = 50.0` | 210 | 190 | 200 | 170 |
| `experience = 100.0` | 110 | 100 | 100 | 88 |

The rate multiplies the experience of monsters. The rewards of quests stay the same.

A sharing party gets 20 percent more for each member after the first and splits it. If all eight kill at the same speed, each gets 2.4 times the experience of a lone player.

## Quests that are left out

| Quests | Chinese | European | EXP in one round, up to level 109 |
| --- | ---: | ---: | ---: |
| Daily, can be done every day | 80 | 80 | 29,004,640 |
| With a boss, once | 13 | 13 | 566,163,422 |
| With a boss, again and again | 7 | 7 | 24,447,041 |
| For a job | 84 | 84 | 54,129,210 |

The bosses have millions of HP and come back after half an hour to several hours, so these quests are for groups.

## Assumptions

- **Kill times:** [leveling-kill-times.tsv](leveling-kill-times.tsv) names the gear, skills and conditions of each line. Best ordinary gear of the level without upgrades or blue options, no timed buffs, one monster at a time, MP never runs out.
- **Between two kills:** 3 seconds to walk, pick up and drink. This is a guess. The Auto-Hunt of the official client alone waits 1 to 1.5 seconds before it picks something up.
- **Each quest:** 5 minutes to walk and talk. Also a guess.
- **Monsters:** ordinary field monsters closest to the own level, by the number of their nests. Champions and giants give more for more HP, so they change the number of kills more than the time.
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
