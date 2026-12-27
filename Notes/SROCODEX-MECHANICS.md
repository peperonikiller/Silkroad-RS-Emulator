# Silkroad mechanics reference (from SRO Codex)

Game rules and numbers for server work, condensed from the 49 articles at <https://srocodex.com/mechanics>, read on 2026-12-26. Written in our own words. Each section links its source article.

> [!WARNING]
> **This is a secondary source, not official iSRO 1.696 evidence.** The site says its data comes from the **IronSro v3.2** private-server files (client, database and scripts). Use it to form a hypothesis or pick a starting value. Confirm against our own 1.696 data and the official client before changing server behavior, as [AGENTS.md](../AGENTS.md) requires. Mark any value taken from here as unverified until then.

## Find a topic

Search this file for the term, or jump to a section.

| Working on | Section |
| --- | --- |
| Stats, HP/MP, level XP, SP, party XP, job XP | [1 Character](#1-character) |
| Damage, block, criticals, cast rules, knockdown | [2 Combat](#2-combat) |
| Status effects, pills, resistance | [3 Statuses](#3-statuses) |
| Buff stacking, speed, heals, reflect, walls, links | [4 Buffs, speed and healing](#4-buffs-speed-and-healing) |
| Natural recovery, potions, berserk | [5 Recovery, potions and berserk](#5-recovery-potions-and-berserk) |
| Death penalty, PK, capes, logout, disconnect | [6 Death, PK and logout](#6-death-pk-and-logout) |
| Monster aggro, AI, ranks, spawns | [7 Monsters](#7-monsters) |
| Gear, seals, sets, alchemy, stones | [8 Items and alchemy](#8-items-and-alchemy) |
| Drops, loot ownership, shop prices | [9 Drops, loot and shops](#9-drops-loot-and-shops) |
| Uniques, quest dungeons, Qin-Shi, Medusa, Roc, Egypt, Jupiter, Forgotten World | [10 Bosses and dungeons](#10-bosses-and-dungeons) |
| Teleports, return scrolls, weather | [11 Travel and weather](#11-travel-and-weather) |
| Trading, hunters, thieves, horses, attack pets | [12 Jobs and pets](#12-jobs-and-pets) |
| Battle Arena, Fortress War, forge | [13 Arena and fortress](#13-arena-and-fortress) |
| Guilds, unions, academy | [14 Guild and academy](#14-guild-and-academy) |
| Player terms | [15 Glossary](#15-glossary) |
| Contradictions and doubtful claims | [16 Check before use](#16-check-before-use) |

## 1 Character

### Creation and stats

Sources: [character](https://srocodex.com/mechanics/character), [stats](https://srocodex.com/mechanics/stats)

- Creation choices: name, race (Chinese or European), gender, face and hair, starting gear.
- STR and INT start at 20. Each level gives 5 points: 1 STR and 1 INT automatically, 3 free.
- Floor for each stat: `20 + (level − 1)`. Free points placed: `3 × (level − 1)`.
- `max HP = STR × 10 × 1.02^(level − 1)`; `max MP = INT × 10 × 1.02^(level − 1)`; item and buff bonuses are extra.

| Stat | Source and effect |
| --- | --- |
| Physical attack | STR × weapon STR factor + weapon attack (with plus), then multiplied by weapon mastery, up to `1 + 90/100`. A staff or bare hand still uses a small share of STR |
| Magical attack | INT × weapon INT factor + weapon magical attack. Mastery does not multiply it; magic passives do |
| Physical / magical defence | Each armor slot converts a share of STR / INT and adds its flat value. Empty slots still give a little. A shield adds to the total |
| Attack rate, parry rate | `10 + level` plus items. They shift damage within its range and never cause a miss |
| Critical | From items, stones, lines and passives only. Physical blows only |
| Block | Shield, its lines and passives. Applies to physical and magical blows |
| Absorb | Divides the blow before defence is subtracted |
| Immunity (elemental) | Percentage off status strength; 100 % prevents it |
| Resistance (elemental) | Shortens the status further |
| Status resistance (buffs) | Lowers the chance of non-elemental statuses |

Hidden from the character window: stat balance (up to ×1.2), level bonus (3 % a level, up to 30 %) and mastery passives.

### Masteries

Source: [masteries](https://srocodex.com/mechanics/masteries)

- No mastery may exceed character level.
- Chinese total: 300 up to level 100, then 3 × level (330 at 110, 360 at 120).
- European total: 2 × level (160 at 80, 220 at 110).
- Weapon and armor passives switch off while the required gear is not worn.

| Mastery | Weapons | Role |
| --- | --- | --- |
| Bicheon | Sword or blade, with shield | Chains, knockdown, stun, shield skills. Sword leans magical, blade physical |
| Heuksal | Spear, glaive | Long chains, multi-target sweeps, knockdown |
| Pacheon | Bow | Range, volleys, dash, hawk |
| Cold | none | Freeze, frostbite, cold imbue, defensive buffs, walls |
| Lightning | none | Lightning imbue, shock, fast strikes, attack-speed buffs |
| Fire | none | Fire imbue, burn, area blows, damage buffs |
| Force | none | Healing, cures, resurrection, buffs |
| Warrior | One-handed sword with shield, two-handed sword, axes | Heavy blows, knockdown, taunts, defence buffs |
| Rogue | Crossbow, daggers | Range or melee, stealth, poison |
| Wizard | Staff | Earth, cold, fire and lightning magic, area, walls, teleport step |
| Warlock | Dark staff | Damage over time, curses, debuffs |
| Cleric | Cleric rod | Healing, cures, resurrection, resistance buffs |
| Bard | Harp | Party songs and dances, mana, slows |

European armor: Warrior opens heavy and light, Rogue light, Cleric light and robe, other casters robe. A character may wear what any of its masteries allows.

### Experience per level

Source: [levels](https://srocodex.com/mechanics/levels)

| Level | To next level | Total from level 1 |
| ---: | ---: | ---: |
| 1 | 118 | 0 |
| 5 | 2,938 | 3,526 |
| 10 | 23,500 | 52,290 |
| 15 | 96,938 | 300,216 |
| 20 | 282,000 | 1,124,480 |
| 25 | 707,587 | 3,302,894 |
| 30 | 1,388,803 | 8,079,512 |
| 40 | 4,387,323 | 33,589,899 |
| 50 | 10,857,676 | 103,332,625 |
| 60 | 23,760,997 | 264,303,519 |
| 70 | 73,406,955 | 711,816,667 |
| 80 | 147,400,127 | 1,750,591,552 |
| 90 | 281,672,373 | 3,778,554,463 |
| 100 | 1,406,035,568 | 10,468,549,916 |
| 110 | 4,044,607,839 | 32,079,153,627 |
| 120 | 22,755,008,066 | 149,190,899,251 |
| 130 | 47,156,004,475 | 476,272,076,795 |
| 140 | 103,622,218,294 | 1,145,540,894,520 |

### Experience from a kill

Applied in this order. Minimum 1 XP.

1. **Rank:** champion ×2, elite ×4, giant ×15. A party monster is a further ×7.5 on top of rank. Uniques use their own value.
2. **Damage share:** proportional to the monster HP you removed.
3. **Level gap:**

| Monster relative to you | XP kept |
| --- | ---: |
| 3 below to 10 above | 100 % |
| 4–6 below | 90 % |
| 7 below | 40 % |
| 8 below | 25 % |
| 9 or more below | 10 % |
| More than 10 above | −2 % per extra level, floor 10 % |

4. **Stronger monster:** unless it is 3 or more levels below you, +3 % per level counted from 3 below. That is +9 % at equal level and +39 % at 10 or more above.
5. **Sharing-party bonus** for monsters above you: Chinese +15 % at 5 levels, +30 % at 7, +45 % at 9. Europeans +30 %, +60 %, +90 %.

Steps 4 and 5 add together: a European in a sharing party against a monster 9 above gets ×2.26 (1 + 0.36 + 0.90).

**Mastery gap.** For each level your single highest mastery is behind your character level, XP drops 10 % and skill XP rises 10 %, capped at nine levels. It is recalculated on level-up or mastery change and stops applying above mastery 120.

| Levels behind | XP | Skill XP |
| ---: | ---: | ---: |
| 0 | ×1 | ×1 |
| 1 | ×0.9 | ×1.1 |
| 3 | ×0.7 | ×1.3 |
| 5 | ×0.5 | ×1.5 |
| 9 or more | ×0.1 | ×1.9 |

**Skill XP.** Same steps, but the base is relative: an ordinary monster of your level is 100, one with three times the normal XP is 300. 400 skill XP = 1 SP.

### Party XP sharing

- The party's damage counts as one. Eligible members are alive, in the same place and within 100 m of the kill.
- Split is by level: levels 60 and 40 split 60:40.
- Bonus with at least one European: +20 % for each European after the first, +10 % for each Chinese. All-Chinese: +10 % for each member after the first.
- With three or more members and a highest level of 21 or more, a member holding over 70 % of the summed levels gets half the party bonus.
- A party monster below the party's average level pays everyone half.
- The per-member steps above are then applied with each member's own level.

| Party | Multiplier |
| --- | ---: |
| 2 / 4 / 8 Chinese | ×1.1 / ×1.3 / ×1.7 |
| 2 / 4 / 8 Europeans | ×1.2 / ×1.6 / ×2.4 |
| 1 European + 7 Chinese | ×1.7 |
| 4 Europeans + 4 Chinese | ×2.0 |

### Job levels

Trader, hunter and thief share one table.

| Job level | To next level | Total |
| ---: | ---: | ---: |
| 1 | 70,875 | 0 |
| 2 | 2,388,750 | 70,875 |
| 3 | 8,793,750 | 2,459,625 |
| 4 | 38,745,000 | 11,253,375 |
| 5 | 91,665,000 | 49,998,375 |
| 6 | 240,187,500 | 141,663,375 |
| 7 | max | 381,850,875 |

## 2 Combat

### Casting and timing

Source: [combat](https://srocodex.com/mechanics/combat)

- Skill bar: four pages (F1–F4) of ten slots. Slots can hold weapons and shields; equipping a two-handed weapon removes the shield and the reverse.
- Out-of-range casts walk into range and then cast. One queued action is kept while busy; a newer press replaces it.
- Reach = skill range (or weapon range if the skill has none) + both body sizes. Line of sight is required.
- The body is locked for preparing + casting + action time. A chain is one long cast. Projectile damage lands on arrival.
- Cooldowns start after that; some are shared by a group.
- Imbues apply at once, even during another swing.
- Some skills cost HP: a share of maximum at the start and a share of current HP on completion. Toggles charge MP every few seconds and end when it cannot be paid.
- **Biased rolls:** criticals, blocks, knockdowns and status chances use a running account per skill and body. A failure raises the next chance, a success lowers it, so the long-run rate equals the tooltip. Drops and alchemy do not use this.

### Knockdown and knockback

`chance = written × 2 × skill level ÷ (skill level + target level)`, capped at 75 %.

- Example with a written 50 % at skill level 110: 55 % against a target 20 levels lower, 50 % at equal level, 46 % at 20 levels higher.
- Knockdown lasts the recovery time plus the skill's action time, with no movement or skills. Knockback blocks walking for 2 seconds but allows skills.
- A target behind a protective wall cannot be knocked down or pushed. Monsters have separate flags for each effect.

### Stealth, traps and detection

- Stealth halves movement speed. The first blow from it deals bonus damage. Attacking or being hit ends it. Allies always see the character.
- Detection works by kind and level: a wizard's Detect finds invisibility up to its level, never rogue stealth.
- Traps are laid at the caster's feet, trigger on the first nearby enemy and are visible only to the caster's side.

### Damage order

Source: [damage](https://srocodex.com/mechanics/damage)

1. **Block** roll. A blocked blow does nothing.
2. **Critical** roll, physical only: ×2.
3. **Position in the attack range.** The skill's flat amount is added to both ends, then the range is multiplied by `1 + mastery/100` (mastery capped at 90).
   - `centre = (attack rate ÷ parry rate × 0.5 + level bonus) × 100`, clamped to 10–90.
   - Draw three numbers from 0–100, keep the smallest, move that far up or down from the centre with even odds.
   - There is no miss.
4. **Defence:** `damage = blow ÷ (1 + absorb%/100) − defence`, matching physical or magical. Some skills can ignore monster defence on a roll.
5. **Multipliers:** skill power %, mastery passives, damage buffs (these add to each other), berserk ×2, critical ×2 (×4 together).
6. **Level and balance:** +3 % per level above the target, up to 30 %. Player balance up to ×1.2 from STR (physical) or INT (magical) for the level. Monsters use ×1.
7. **Floor:** if less than 5 % of the blow remains, it becomes a small random scratch.
8. **Last:** curses on either side, flat bonuses, and extra damage against knocked-down targets or targets with a named status.

Other damage:

- Damage over time pulses every 2 seconds unless the skill says otherwise. Magical absorb reduces burn; poison is not reduced.
- Life drain uses one number for damage and healing. Some skills remove a share of target HP without defence.
- Returned damage goes straight to HP, ignoring defence and block.
- Petrify removes a share of maximum HP every few seconds, ignoring defence.

### Block

Source: [block](https://srocodex.com/mechanics/block)

- Chance is additive: shield white stat + block line + passives + buffs − attacker's anti-block bonus. No shield means a base of 0. No cap is applied below 100 %.
- A blocked blow also prevents its stun, poison and knockdown. Multi-hit skills roll per hit.
- Block does not stop existing damage-over-time ticks, returned damage, or debuffs without damage.

| Shield | Block rate |
| --- | ---: |
| Plain, any degree | 10–20 % |
| Star, degree 8–11 | 14–23 % |
| Moon | 15–24 % |
| Sun | 16–25 % |

- Example at 110: shield 20 + line 3 + Shield Protection 12 = 35 %. Sun Guard Shield adds 44 for 15 s (79 %) and returns after one minute.
- Mountain, Giant and Sun Guard Shield cover physical only. Bloody Emperor Storm covers spells only. The shield and Shield Protection cover both.

### Skill types

Source: [skill types](https://srocodex.com/mechanics/skill-types)

- Damage over time: one of a kind per body; recasting refreshes.
- Dash moves to the target as part of the blow and is unaffected by movement speed.
- Taunt adds threat. Mirage clears a monster's threat.
- Aura buffs cover allies in range; walls have their own durability; toggles run until switched off or unpaid; links share damage, move threat, or return mana.

### Multi-target skills

Source: [area skills](https://srocodex.com/mechanics/area-skills)

- The only shape is a circle around the target (or caster), height included. Cones and lines are visual only.
- The target counts toward the maximum. Each body takes full damage with its own defence, block, critical and status roll.
- Lightning jumps reach up to three bodies within 10 m of the target.
- Limited heals pick the lowest HP in range. "Your party" skills need actual party membership.

| Chinese skill | Bodies | Radius | European skill | Bodies | Radius |
| --- | ---: | ---: | --- | ---: | ---: |
| Ocean Blade Force line | 3 | 2–3 m | Bash and warrior sweeps | 3 | 0.5–2 m |
| Ghost Spear | 5 | 3–4.5 m | Rapid Shot | 3 | 10 m |
| Flying Dragon | 3 | 0.6 m | Axis Quiver | 7 | 5 m |
| Autumn Wind | 3 | 1 m | Meteor | 3 | 3 m |
| Celestial Beast Arrow | 4 | 5 m | Chain Lightning | 3 | 10 m |
| Mind Bow - Lighting | 5 | 24 m | Earth Quake | 5 | 10 m |
| Crane's Thunderbolt | 3 | 10 m | Blizzard | 5 | 15 m |
| Lion Shout | 3 | 2 m | Charged Squall | 5 | 10 m |
| Snow Storm - Multi Shot | 5 | 7 m | Dark Breath and ravages | 3 | 7–10 m |
| Flame Wave - Disintegrate | 5 | 7 m | Justice Cross | 3 | 5 m |
| Frost Nova - Ice Field | 5 | 5 m around caster | | | |

## 3 Statuses

Sources: [statuses](https://srocodex.com/mechanics/statuses), [status numbers](https://srocodex.com/mechanics/status-numbers), [potions](https://srocodex.com/mechanics/potions)

### Effects

| Status | Effect |
| --- | --- |
| Stun, sleep, frozen | No movement or skills; interrupts the current cast |
| Petrify | No action or potions; loses a share of maximum HP every few seconds |
| Root | No walking or dashing; casting allowed |
| Frostbite, slow | Movement halved. Both together halve it twice |
| Shock | Parry rate halved |
| Darkness | Attack rate lowered |
| Short sight | Reach lowered |
| Disease | Other statuses treat the target as ten levels lower |
| Bleeding, poison, burn | Damage pulses |
| Panic / combustion | HP / MP recovers less, and that potion waits 4 s longer |
| Curses | Lower defence, damage dealt, or maximum HP and MP, or raise damage taken |
| Zombie | HP potions take health, stopping at 1 HP. MP potions and heal skills still work. No natural recovery |

A blow always wakes a sleeper and has a 1 in 4 chance to end a stun.

### Elemental statuses

Frozen, frostbite, shock, burn, poison and zombie:

`seconds = (strength × (1 − immunity) − resistance) × seconds per point`. Nothing left means the status does not land. Immunity shortens the status but does not lower its chance.

Strength at level 110: 240 for the best Chinese skills, 236 for European. Accessories give up to 20 % immunity each, 80 % over four.

| Status | Per point | No immunity | 40 % | 80 % |
| --- | ---: | ---: | ---: | ---: |
| Frozen | 0.1 s | 23.3 s | 14.0 s | 4.7 s |
| Frostbite | 0.25 s | 60 s | 36 s | 12 s |
| Shock | 0.5 s | 120 s | 72 s | 24 s |
| Burn | 0.75 s | 180 s | 108 s | 36 s |
| Poison | 1 s | 240 s | 144 s | 48 s |
| Zombie | 0.75 s | 180 s | 108 s | 36 s |

### Other statuses

Duration is written in the skill and ignores accessories. Against a target above the skill's level, chance falls by 5 % of itself per level (floor one tenth) and duration by 2.5 % per level (floor one half).

| Target above skill | 80 % chance becomes | 5 s stun lasts |
| ---: | ---: | ---: |
| 0 | 80 % | 5 s |
| 5 | 60 % | 4.4 s |
| 10 | 40 % | 3.8 s |
| 15 | 20 % | 3.1 s |
| 20+ | 8 % | 2.5 s |

| Example | Status | Lasts | Chance |
| --- | --- | ---: | ---: |
| Daze | Stun | 5 s | 80 % |
| Axis Quiver | Stun | 5 s | 50 % |
| Slumber | Sleep | 20 s | 80 % |
| Root | Root | 10 s | 80 % |
| Lightning Shock | Fear | 10 s | 80 % |
| Earth Quake | Slow | 20 s | 30 % |
| Mortal Wounds | Bleeding | 30 s | 20 % |
| Decayed | Bleeding | 10 s | 25 % |
| Physical Raze | Curse | 30 s | 80 % |

Pulse examples at level 110, every 2 s: strong bleeding 479, poison about 1,000.

### Cures

- **Universal pill:** acts on all six elemental statuses at once. If pill strength is enough the status ends; otherwise its remaining time is cut by that much.
- **Purification pill:** picks one other status at random. Certain up to pill level (3, 6, 9 or 12 by grade), then less likely per level above. A failed roll leaves it.
- Cure skills follow the same two rules.
- Stun, petrify, confusion and combustion cannot be cured.
- Resistance buffs of the same kind do not add; the stronger applies.

| Universal pill | Strength | Share of elemental statuses ended outright |
| --- | ---: | ---: |
| Small | 36 | about 5 % |
| Medium | 68 | about 15 % |
| Large | 108 | about 28 % |
| Special small | 172 | about 51 % |
| Special medium | 228 | about 73 % |
| Special large | 268 | about 88 % |

## 4 Buffs, speed and healing

### Buff rules

Source: [buffs](https://srocodex.com/mechanics/buffs)

- Flat parts add first, then summed percentages scale the result (+20 % twice is +40 %). Some flat buffs are capped at a share of the existing stat. Speed is the exception and multiplies.
- The same buff refreshes. A different buff of the same family is refused while one is active.
- A new speed buff puts the old one on hold; the old one resumes when the new one ends.
- Buffs can be cancelled from their icon, and end when the required weapon or armor is removed. Links end on the ally when the caster changes weapon.
- "Extreme" buffs carry a matching penalty. Buff scrolls follow the same rules as skills.
- A maxed mastery passive more than doubles its line's damage.

### Speed

Source: [speed](https://srocodex.com/mechanics/speed)

Base: walk 1.6 m/s, run 5 m/s at every level. STR, INT and boot plus have no effect.

One of these at a time:

| Source | Bonus | Lasts |
| --- | ---: | ---: |
| Grass Walk - Speed (85) | +77 % | 12 min |
| Ghost Walk - God (110) | +95 % | 14 min |
| Moving March (60) | +70 % | 10 min |
| Swing March (110) | +120 % | 10 min |
| Scud (110) | +168 % | 15 s |
| Drug of wind / gales / typoon | +50 / +75 / +100 % | 30 min |
| Moving Speed Scroll | +50 % | 1 h |
| Beginner scroll of movement | +100 % | 1 h |
| Bandit Fortress blessing | +100 % | 1 h |

These multiply on top: full armor set, berserk ×2, honor and job rank bonuses, a few Item Mall blessings. Example: 2.2 × 1.2 = 2.64.

| Full six-piece set | Speed | Skill MP cost |
| --- | ---: | ---: |
| Garment, robe | +20 % | −20 % |
| Protector, light armor | +10 % | −10 % |
| Armor, heavy armor | none | none |
| Mixed or incomplete | none | none |

Reference speeds at level 110, m/s: full garment 6; Drug of gales 8.8; Red Horse 9; Tiger Girl 9; Ghost Walk 9.8; Dragon Horse 10.5; Swing March 11; Ghost Walk in garment 11.7; Ironclad Horse 12; Swing March in robe 13.2; Scud 13.4; Coldwalk Horse 13.5; Flamewalk Horse (level 90) 15; Item Mall mounts Pegasus, Fierce Tiger, Ostrich, Wild Pig and Beetle (level 5) 15.

Frostbite, slow and stealth each halve speed. Root stops walking.

### Healing

Source: [healing](https://srocodex.com/mechanics/healing)

`heal = skill flat part + weapon magical attack × skill %`, with the weapon part scaled by INT balance (full INT gets nearly all, pure STR about a quarter). No roll and no critical. The weapon is read at cast time, so heal-over-time ticks keep their value after a weapon swap.

Example, Holy Recovery at 110 with a +0 Capricorn Sacred Wing rod: full INT 22,659; pure STR 15,490; no weapon part 12,662.

| Skill at mastery 110 | Flat | Weapon | Cooldown | Targets |
| --- | ---: | ---: | ---: | --- |
| Healing Breath | 5,981 | 150 % | 1.8 s | 1 |
| Holy Recovery | 12,662 | 300 % | 5 s | 1 |
| Healing Favor | 5,649 | 150 % | 3 s | up to 3 |
| Group Healing Breath | 5,649 | 150 % | 5 s | nearby party |
| Holy Group Recovery | 11,963 | 300 % | 15 s | nearby party |
| Healing Orbit | 4,432 every 2 s for 16 s | 105 % | 10 s | nearby party |
| Holy Recovery Division | 4,187 every 5 s for 5 min | 105 % | 20 s | 1 at a time |
| Self Breathing Heal | 6,964 | none | 2.1 s | self |
| Heal - Full Hand | 12,662 | none | 3 s | up to 2 |
| Heal - True Hand | 2,955 every 2 s for 16 s | 105 % | 10 s | nearby party |
| Heavenly Vigor - Heaven and Earth | 11,963 | 300 % | 15 s | up to 8 |
| Mana Wind (MP) | 6,331 | 150 % | | |
| Mana Orbit (MP) | 3,589 every 2 s for 16 s | 90 % | | |

- Dancing of Healing (+34 %) and Dancing of Vitality (+46 %) are read from the healed character and raise only the flat part. A dance needs a second bard playing.
- Healing someone in combat adds threat equal to half the amount healed.
- Grad Reverse resurrects with 15,195 HP and MP, independent of weapon.

### Returned, shared and absorbed damage

Source: [damage sent back](https://srocodex.com/mechanics/damage-sent-back)

| Skill | Chance per blow | Physical | Magical | Range |
| --- | ---: | ---: | ---: | ---: |
| Damage Return (warrior, passive) | 20 % | 130 % | none | 10 m |
| Reflect (warlock, 45 s, recast 2 min) | 35 % | 135 % | 135 % | 15 m |

The amount is based on damage actually lost after defence. The defender still takes the blow. It can kill.

| Wall | Stops | Durability (104–109) | MP every 5 s |
| --- | --- | ---: | ---: |
| Iceberg Wall | Physical | 21,334 | 1,067 |
| Fire Wall - God | Magical | 24,616 | 1,231 |

- One wall at a time; the newest replaces the old. The wall has about 100 % absorption of its own, so it loses roughly half the blow. Imbued magical damage passes a physical wall.
- Snow Shield - Swift moves 63 % of damage to MP for two minutes at 1.5 MP per point. Snow Shield - Novice moves 25 %.

| Link | Effect | Lasts |
| --- | --- | ---: |
| Physical Fence | 72 % of physical damage to the warrior | 30 min |
| Magical Fence | 69 % of magical damage to the warrior | 30 min |
| Pain Quota | Target keeps 25 %, party shares the rest | 5 min |
| Celestial Protection, Immortal Victor, Dragon Scale | Target keeps 40 %, party shares the rest | 5 min |

- Links hold within 150 m. One caster can keep each on two people. Shares split evenly among nearby members, use the original target's defence, and can kill the receiver.
- Final reductions: Guard Tambour −47 % physical and Mana Tambour −47 % magical while playing; Earth Fence −46 % physical for 20 s.
- Accessory absorb differs: it divides before defence (100 % halves, 200 % leaves a third).

## 5 Recovery, potions and berserk

### Natural recovery

Source: [recovery](https://srocodex.com/mechanics/recovery)

| State | Share of maximum HP and MP every 4 s | Empty to full |
| --- | ---: | ---: |
| Standing still | 0.8 % | 8 min 20 s |
| Sitting | 8 % | 52 s |
| Moving, attacking, casting | 0 | never |
| Idle monster or attack pet | 1.6 % | 4 min 12 s |

- Zombie stops it; panic slows HP and combustion slows MP.
- Sitting (N) and standing take 1.5 s each. A hit, step, attack or cast ends sitting.
- **Recovery lines have no effect** in this source: "HP/MP recovery %" options (Devil stone, avatar lines) multiply a base that is zero for players. See [section 16](#16-check-before-use).

### Potions

Source: [potions](https://srocodex.com/mechanics/potions)

- Flat herbs: `HP = amount × (1 + STR/416) × 1.02^(level − 1)`; `MP = amount × (1 + INT/416) × 1.02^(level − 1)`.
- Delivered in five parts: one fifth at once, then one fifth each second for four seconds.
- Percentage grains restore their share of maximum at once. Nothing exceeds maximum.
- HP and MP potions have separate cooldowns.

| Item | Cooldown |
| --- | ---: |
| Flat potion, Chinese | 1 s |
| Flat potion, European | 15 s |
| Percentage grain | 4 s |
| Universal pill | 1 s |
| Purification pill | 20 s |
| HP potion under panic, MP potion under combustion | +4 s |

### Berserk

Source: [berserk](https://srocodex.com/mechanics/berserk)

Five points fill the gauge. Chance per landed hit on a monster:

| Monster | Chance |
| --- | ---: |
| General, champion, titan, strong elite | 8 % |
| Elite | 16 % |
| Giant | 40 % |
| Unique | fills the gauge |

- Multi-target skills roll per monster. From five levels below you, each further level removes 0.25 %, floor 0.25 %. No gain while berserk. Some items fill all five points.
- Lasts 60 s: damage ×2 (critical ×4), movement ×2. Not usable while dead, trading, running a stall, stealthed or invisible.
- A quest from level 95 gives a stronger version and a title.

## 6 Death, PK and logout

### Death penalty

Source: [death and PK](https://srocodex.com/mechanics/death-and-pk)

No penalty up to level 10. XP loss is a share of the current level, capped as a number of same-level kills:

| Victim | Killed by monster | Killed by player |
| --- | --- | --- |
| Ordinary | 2 %, max 100 kills | 0.4 %, max 20 kills |
| Murderer | 6 %, max 300 kills, up to 60 SP | 2 %, max 100 kills, up to 20 SP |

A level can be lost, but not below 10. Resurrection scrolls return 60 % or 100 %.

| Level | Loss to a monster | Share of level |
| ---: | ---: | ---: |
| 11 | 698 | 2 % |
| 20 | 5,640 | 2 % |
| 40 | 87,746 | 2 % |
| 60 | 286,300 | 1.2 % |
| 80 | 517,000 | 0.35 % |
| 100 | 933,800 | 0.07 % |

| PK points | Item drop chance |
| ---: | ---: |
| 0 | about 5 % |
| 1–3,999 | 30 % |
| 4,000–14,999 | 50 % |
| 15,000–29,999 | 70 % |
| 30,000+ | 100 % |

- With no PK points a random bag item drops; worn gear is safe. With PK points a worn piece is tried first (never the weapon), then the bag. Undroppable items stay.
- Arena matches and instance dungeons: XP cap is one fifth and no item drops. Guild war deaths count as ordinary player kills. Job deaths use job XP.

### PK rules

- Attacks outside jobs and wars need both players at level 20+, different parties, and an attacker with fewer than 15 kills today and under 200,000 PK points.
- Attacking an innocent makes an assaulter; killing one makes a murderer.

| Counter | Change per innocent kill |
| --- | --- |
| PK points | 1,200 for kills 1–2, 2,400 for 3–4, 3,600 for 5–6, and so on |
| PK total (max 15) | +1; raises the price of later kills |
| Daily PK, resets at server midnight | +1, plus 2 for every 5 levels the victim is lower |

- A murderer cannot use return scrolls, ride a transport, use a dimensional gate, open a stall or put on a job suit.
- Points removed per monster kill: 10 if it is 4+ levels above, 7 at 1–3 above, 5 from equal to 3 below, 3 at 4–6 below, 1 at 7+ below.
- Dying as a murderer removes 600 (monster) or 200 (player). At 0 points, PK total falls by 1 every 48 hours. An Indulgence scroll removes points and works only for murderers.

### Free PvP capes

Blue Dragon, White Tiger, Jujak and Hyunmu fight every other color. Prodigy fights everyone in a cape, including Prodigy. No PK points. Growth attack pets cannot be summoned while wearing one.

### Logout and disconnect

Source: [logging out](https://srocodex.com/mechanics/logging-out)

| Situation | Body remains |
| --- | ---: |
| Peace | 5 s |
| Fight within the last 20 s, blow given or taken | 20 s |
| Transport loaded with trade goods | 60 s |

- The menu countdown is 5 s (60 s with goods), can be cancelled and blocks most actions. The menu refuses during combat and teleporting.
- Any lost connection uses the table above. The character stays attackable, does nothing, and a death counts normally. The transport stays too.

## 7 Monsters

### Sight and targeting

Sources: [monsters](https://srocodex.com/mechanics/monsters), [monster AI](https://srocodex.com/mechanics/monster-ai)

| Monster level relative to player | Sight range |
| --- | ---: |
| 4+ above | ×1.4 |
| 1–3 above | ×1.2 |
| Equal to 3 below | ×1 |
| 4–6 below | ×0.8 |
| 7+ below | ×0.6 |

- Aggressive monsters attack on sight, passive ones after a hit. Idle monsters wander near the nest. None flee or keep distance.
- Each monster tracks a target and a runner-up. The first attacker becomes the target. Threat = damage, plus taunt amounts, plus half of healing done to its opponents.
- It switches when the runner-up has more threat, or when the target has not hit it for twice its own attack interval. A closer newcomer may take over, starting with threat as if from one hit.
- Threat-clearing skills make it forget the fight and walk home.

### Skill choice

- Up to ten skills. Rule-based skills come first: once at an HP share (never again in that life), or on a timer.
- Otherwise a weighted draw, with a small bonus for skills already in range. Weight 0 is never drawn.
- Delay between attacks: the skill's delay plus a random extra up to one fifth of it. That extra's ceiling is at least 0.5 s and at most 2 s.
- Some monsters cast on spawn or death, or change form by HP.
- Seth: form changes at 70 % and 40 %, a skill at 5 %, three skills every two minutes. Roc: one skill every four minutes, one every seven, summon at 30 %.
- Tiger Girl, Cerberus, Captain Ivy and Uruchi call help below 80 % HP and again for each further tenth lost. Isyutaru, Lord Yarkan and Demon Shaitan use their own rules.

| Rank | Size | HP | Damage |
| --- | ---: | ---: | ---: |
| General | ×1 | ×1 | ×1 |
| Champion | ×1.5 | ×2 | ×1 |
| Giant | ×3 | ×20 | ×1.5 |

### Spawning

Source: [spawning](https://srocodex.com/mechanics/spawning)

A nest has one monster type, a position, a radius and a maximum count. After a kill a random timer starts; one monster appears when it ends, and the timer repeats until the nest is full.

| Area | Delay | Per nest |
| --- | ---: | ---: |
| Level 1–40 | 8–12 s | 3 |
| Level 41–60 | 10–16 s | 4 |
| Level 61–80 | 8–12 s | 4 |
| Level 81–100 | 8–12 s | 3, some 10 |
| Level 101+ | 6–8 s, best 1–5 s | 3, some 8 |
| Qin-Shi slow nests | 80–160 s | 8 |

**Crowd bonus** (China up to about level 60, and around Hotan): each time the average player count reaches the area's step, the delay drops 30 %, up to 80 %. Steps: Mangyang 13; Bandit and Yeti 18; Yeoha 24; Tiger 31; Earth Ghost 92.

**Rank roll at spawn**, typical nest: general 90.1 %, champion 8.4 %, giant 1.5 %. About one in seven successful rolls is a giant. Some nests use 2 %, and about a third never roll.

**Party monsters:** when a nest monster dies with Exp Auto Share on and at least two living members within 100 m of each other, new spawns of that nest have a 1 in 2 chance to be party monsters. Once one has appeared, another qualifying kill is needed.

**Uniques:** 3–6 hours after death, at a freshly drawn position. The timer starts at death.

## 8 Items and alchemy

### Gear basics

Sources: [items](https://srocodex.com/mechanics/items), [sets](https://srocodex.com/mechanics/sets)

- Degree 8 is worn from about level 62, degree 10 from 90, degree 11 from 101.
- Slots: weapon, shield (one-handed weapons only), six armor pieces, earring, necklace, two rings.
- Seal ladder: degrees 1–10 and 12 plain → Star → Moon → Sun; degree 11 plain → Nova → Egypt A → Egypt B.
- Degrees 1–10 have three plain grades. Star, Moon and Sun match grades one, two and three but need only the first grade's level.

| Degree 10 Chinese sword | Level | Physical attack | Critical |
| --- | ---: | ---: | ---: |
| Oblivion Break Heaven | 90 | 1,034–1,238 | 3–15 |
| Legendary Break Heaven | 98 | 1,313–1,569 | 3–15 |
| Star | 90 | 1,202–1,437 | 4–16 |
| Moon | 90 | 1,392–1,664 | 5–17 |
| Sun | 90 | 1,610–1,922 | 6–18 |

**Degree 11 sets.** A: Destruction armor, unnamed accessory set, Power weapon, Protection shield. B: Immortality armor, Legend accessories, Fight weapon, Guard shield.

| Set | 2 pieces | 4 pieces | 6 pieces |
| --- | --- | --- | --- |
| A armor | +1 plus | +1 plus, resistances +10 | +2 plus, resistances +10 |
| B armor | +1 plus | +2 plus, resistances +10 | +4 plus, resistances +10 |
| A accessories | +1 plus | +2 plus | |
| B accessories | +2 plus | +4 plus | |

Only the highest step reached applies. Set weapons and shields give no set bonus. Sold for gold in Alexandria by Bakara (Hunter Union) and Luresia (Thief Union). Roc sets (Red Lightning, Red Thunder, Red Storm) have their own rarity class.

### Enhancement

Source: [alchemy](https://srocodex.com/mechanics/alchemy)

Chance = elixir chance + powder chance (if the total is under 100) + 5 for an item Lucky charge (if still under 100; the charge is spent either way) + 5 for Premium + 1 per avatar Lucky line (up to 4). Clamped to 10–100 %. The roll is one number from 0 to 99, successful when below the chance. Degree, seal, history, place and time have no effect.

| Step | Elixir | Intensifying | Intensifying + Lucky Powder | Intensifying + Lucky Magic Powder |
| --- | ---: | ---: | ---: | ---: |
| +0 → +1 | 25 % | 50 % | 100 % | 100 % |
| +1 → +2 | 20 % | 40 % | 70 % | 80 % |
| +2 → +3 | 15 % | 30 % | 50 % | 60 % |
| +3 → +4 | 10 % | 19 % | 27 % | 39 % |
| +4 → +5 through +8 → +9 | 10 % | 17 % | 25 % | 37 % |
| +9 → +10 and up | 10 % | 12 % | 20 % | 22 % |

The plain elixir's raw value from +9 is 5 %, raised by the 10 % floor. Lucky Powder (14th) adds 100, 50, 30 and 12 for the first four steps, 50, 25, 25 and 12 for the next four, then 10 and 1.

**Failure:**

| Plus before | Plus after |
| --- | --- |
| +0 to +3 | +0 |
| +4 and up | +0, or +4 if an Astral charge is spent |

From +5 up, a failure also does one of these at even odds:

- The item is destroyed, unless an Immortal charge is spent. Item Mall gear never breaks. Immortal does not protect the plus.
- Maximum durability drops, unless a Steady charge is spent.

An Advanced Elixir adds one or two more plus without a roll.

Calculator averages for Intensifying + Lucky Powder with Immortal and Astral, useful as simulation checks:

| Target | Single try | No failure | Elixirs | Immortal | Astral |
| ---: | ---: | ---: | ---: | ---: | ---: |
| +1 | 100 % | 100 % | 1.0 | 0 | 0 |
| +2 | 70 % | 70 % | 2.9 | 0 | 0 |
| +3 | 50 % | 35 % | 7.7 | 0 | 0 |
| +4 | 27 % | 9.4 % | 32 | 0 | 0 |
| +5 | 25 % | 2.4 % | 36 | 0 | 3.0 |
| +6 | 25 % | 0.6 % | 52 | 1.5 | 15 |
| +7 | 25 % | 0.1 % | 116 | 7.5 | 63 |

Reaching +7 averages 2,150 elixirs with no stones (7.5 items broken) or with Immortal only, 116 with Immortal and Astral, and 84 with Luck added (5.1 Immortal, 36 Astral, 51 Luck). Without charges, +5 averages about 135 elixirs.

Supply: Intensifying Elixirs drop from level 15 up, about 1 in 1,100 kills at 15 and 1 in 600 at the top. The Arena Item Manager also sells them. Lucky Powder is sold by grocery traders (Jinjin, Bajel, Warda and others) and is not dropped.

### Magic stones

- Adds or replaces one blue line on an item of the same degree. Most succeed half the time.
- Always succeed: Luck, Immortal, Astral, Steady, Assimilation prevention. These add charges, up to 6. Astral needs Immortal and cannot exceed its charge count.
- The number of lines is limited per item.

### Attribute stones

Rerolls one white stat, 50 % success, and keeps the new value even if lower. The percentage is the position between the item's minimum and maximum.

| New position | Chance |
| ---: | ---: |
| 0 % | 51.8 % |
| 22 % | 28.5 % |
| 42 % | 13.5 % |
| 61 % | 5.0 % |
| 81 % | 1.2 % |
| 100 % | 0.08 % |

Afterwards the stone may assimilate: another white stat or blue line changes at random, by a chance set on the stone. An Assimilation prevention charge stops it.

Stones are made from a jade tablet (magic) or ruby tablet (attribute) plus earth, water, fire and wind elements. Elements come from dismantling monster by-products or gear below degree 12.

### Magic stone values

Source: [stone limits](https://srocodex.com/mechanics/stone-limits)

Each listed value is equally likely. Average stones needed for the best value, including the 50 % failure, is twice the list length (3 values: 6; 6 values: 12).

| Line and slot | Degree | Values |
| --- | --- | --- |
| STR, INT (all worn gear) | 1–4 | 1, 2, 3 |
| | 5–6 | 1, 2, 3, 4 |
| | 7–8 | 1, 2, 3, 4, 5 |
| | 9–10 | 1, 2, 3, 4, 5, 6 |
| | 11 | 1, 2, 3, 4, 6, 7 |
| | 12 | 1, 2, 3, 4, 6, 8 |
| HP, MP (head, chest, legs) | 1 | 5, 10, 20, 30 |
| | 2 | 5, 10, 20, 30, 50 |
| | 3 | 5, 10, 20, 30, 50, 70 |
| | 4 | 5, 10, 30, 50, 70, 100 |
| | 5 | 10, 20, 30, 50, 100, 150 |
| | 6 | 10, 20, 30, 50, 100, 200 |
| | 7 | 10, 30, 50, 100, 150, 250 |
| | 8 | 10, 30, 70, 150, 250, 400 |
| | 9 | 30, 70, 150, 250, 400, 600 |
| | 10 | 70, 150, 250, 400, 600, 850 |
| | 11 | 150, 250, 400, 600, 850, 1,300 |
| | 12 | 250, 400, 600, 850, 1,300, 1,700 |
| Attack rate (weapon), parry rate (armor) | 1–3 | 5, 10, 20 % |
| | 4–6 | 5, 10, 20, 30 % |
| | 7–9 | 5, 10, 20, 30, 40 % |
| | 10–12 | 5, 10, 20, 30, 40, 60 % |
| Critical (weapon), block (shield) | 1–4 | 1 |
| | 5–9 | 1, 1, 1, 2, 2 |
| | 10–12 | 1, 1, 2, 2, 3 |
| Durability | 1–2 | 10, 20, 30, 60 % |
| | 3–4 | 10, 20, 30, 60, 80 % |
| | 5–6 | 10, 20, 30, 60, 100 % |
| | 7–8 | 10, 20, 30, 60, 80, 120 % |
| | 9–10 | 10, 20, 30, 60, 100, 160 % |
| | 11–12 | 10, 30, 60, 80, 120, 200 % |
| Frost, burn, shock, poison, zombie (accessories) | 1 | 1, 3, 5 % |
| | 2 | 1, 3, 5, 10 % |
| | 3–4 | 1, 3, 5, 10, 15 % |
| | 5–12 | 1, 3, 5, 10, 20 % |

| Rare stone | Slot | Degree 8 | 9 | 10 | 11 |
| --- | --- | ---: | ---: | ---: | ---: |
| Guardian (stun) | Necklace | 2–8 % | 2–9 % | 2–10 % | 3–11 % |
| Sorrow (sleep) | Earring | 30–40 % | 35–40 % | 35–50 % | 40–50 % |
| Incandescence (disease) | Ring | 17–20 % | 18–20 % | 21–25 % | 22–25 % |
| IronHeard (fear) | Ring | 17–20 % | 18–20 % | 21–25 % | 22–25 % |

White stat spread, degree 10 examples:

| Stat | Lowest | Highest |
| --- | ---: | ---: |
| Blade physical attack | 1,100–1,265 | 1,169–1,343 |
| Blade attack rate | 119 | 220 |
| Blade critical | 1 | 13 |
| Spear or glaive critical | 4 | 16 |
| Chest physical defence | 198.2 | 210.4 |
| Chest parry rate | 22 | 57 |
| Shield block rate | 10 | 20 |
| Ring absorption | 20.5 | 20.9 |

## 9 Drops, loot and shops

### Drop order

Source: [drops](https://srocodex.com/mechanics/drops)

1. The monster's own items, each rolled separately.
2. Its drop group: one roll to enter, then a set number of picks.
3. Unique extras.
4. Shared table rolls for its level. Rolling stops at the item limit.

Each roll visits eight slots, at most one item each: gold; gear; potion; cure; elixir; tablet; ammunition or scroll (even odds); magic or attribute stone (even odds).

| Rank | Rolls | Item limit | Tries per slot |
| --- | ---: | ---: | ---: |
| General | 1 | 8 | |
| Champion | 2 | 9 | |
| Giant | 5 | 30 | 4 |
| Elite | 4 | 20 | |
| Strong elite | 8 | 30 | |
| Titan | 60 | 60 | |
| Unique, Unique 2 | 10 | 60 | 30 |
| Roc | 37 | 250 | 500 |

Party monsters try each slot 9 times.

- **Gear level:** drawn from the monster's level table. Pieces needing a higher level step down within the same kind.
- **Race:** follows the monster's region; mixed regions pick one each time.
- **Sealed:** about 1 in 1,000 gear slots uses the Star/Moon/Sun table.
- **Plus:** up to +7. From degree 9 (and the best degree 8) always +0.

| Unique extras | Most uniques | Roc |
| --- | ---: | ---: |
| Gear draws | 5–10 | 8–16 |
| Elixirs | up to 2 | 20–30 |
| Tablets | none | 20–30 |
| Return scrolls | 10–20 | 10–11 |

- Unique 2: one or two gear draws, one or two elixirs, no scrolls. Some later bosses have their own numbers.
- Unique gear keeps only pieces that roll blue lines (about three in ten) and excludes accessories. Plus odds: +1 36 %, +2 28 %, +3 20 %, +4 12 %, +5 4 %.
- **Gold:** monster's own chance, amount uniform between the level's minimum and maximum. Unique ×30, Roc ×1,220, giant and strong elite ×4, party monster ×9.
- Server rate limits: items up to ×3, gold up to ×2.5.

### Loot ownership

Source: [loot](https://srocodex.com/mechanics/loot)

- The side with the most damage owns the drop. A party counts as one side only with Exp Auto Share. Within that party the top damage dealer is the named owner. Attack pet damage counts for its owner.
- 0–30 s: owner only (any party member with Item Auto Share). After 30 s: anyone. After 3 min: removed.
- If the owner leaves the game, the drop is free at once.
- Trade transport goods have no owner and stay 30 min; collecting them needs a transport. Quest items are for their owner only. Pickup pets follow the same rules. Roc's drops have no owner.
- **Item Auto Share:** items go to members in turn, gold is split equally with the remainder to the picker, members must be within 100 m, quest items excluded.
- **Free-For-All:** the owner picks up and keeps items and gold; other members wait 30 s.

### Shop prices

Source: [shop prices](https://srocodex.com/mechanics/shop-prices)

- Price depends on the item (degree, grade, seal) and stack size. Plus, blue lines, white stats, wear, level and town do not count. An item that can no longer be repaired sells for 1 gold.
- Rates: degree 1–2 gear nearly half of the shop price; degree 3+ a little over a third (35 % for most gear); most potions, scrolls and materials a fifth; trade goods the current rate; stolen goods three quarters of it, only at the thieves' merchant.
- Buyback is available in the same shop window. A fortress tax reduces sale income, except for the owner guild and its union.

| One-handed sword or blade | Plain | Star | Moon | Sun |
| ---: | ---: | ---: | ---: | ---: |
| 1 | 427 | | | |
| 3 | 5,490 | | | |
| 5 | 52,500 | 82,775 | 122,500 | 175,000 |
| 7 | 241,150 | 326,900 | 441,350 | 863,800 |
| 8 | 603,400 | 961,800 | 1,275,400 | 1,633,450 |
| 9 | 1,414,700 | 1,697,850 | 1,986,250 | 2,295,650 |
| 10 | 2,272,200 | 2,600,500 | 2,949,100 | 3,550,050 |
| 11 | 3,199,700 | 3,581,550 | 4,228,000 | 3,950,100 |

The degree 11 Moon price above Sun is in the source data.

## 10 Bosses and dungeons

### Open-world uniques

Source: [uniques](https://srocodex.com/mechanics/uniques)

One alive at a time, back 3–6 hours after death.

| Unique | Level | HP | Places | Area |
| --- | ---: | ---: | ---: | --- |
| Tiger Girl | 20 | 598,720 | 11 | Bandit's Mountain Stronghold, North and South Tiger Mountain |
| Cerberus | 24 | 693,072 | 13 | Hill of Desperado, Garden of Gods, Forest of Dusk |
| Captain Ivy | 30 | 1,094,835 | 8 | Amphitheater, Cleopatra's Gate, Haran's Tower, Evil Order Fortress, Minor Asia, Anatolian Plateau |
| Uruchi | 40 | 1,779,528 | 11 | Black Robber Den, Ravine of Death, Tarim Basin |
| Isyutaru | 60 | 4,324,612 | 11 | Karakoram and its Ancient Remains |
| Lord Yarkan | 80 | 9,353,045 | 10 | Niya Remains, North Taklamakan, Temple of Fertility |
| Demon Shaitan | 90 | 12,732,060 | 6 | Mt. Roc peaks of Claw, Wing and Heart |

Apis (103) in the Holy Water Temple also returns after 3–6 hours.

### Quest dungeons

Source: [quest dungeons](https://srocodex.com/mechanics/quest-dungeons)

Shared rules: a party sharing XP and items; everyone inside has the quest or has finished it; only the leader opens it; dead members still get credit; no trade animals. Nearly all are once per character.

| Level | Quest | Boss | HP | Players |
| ---: | --- | --- | ---: | ---: |
| 20 | Cerberus 3 | Hell Cerberus | 693,072 | 8 |
| 30 | Ivy 2 | Ivy | 1,094,835 | 8 |
| 40 | Defeating Goria 7 | Goria | 1,779,528 | 8 |
| 89 | Rahid 6 | Demon Shaitan | 12,732,060 | 8 |
| 90 | Secret Martial Arts Book 4 | Four tomb generals | 27.2 million total | 8 |
| 95 | Vengeful Heart of Tomb Snake | Four snake generals | 29.0 million total | 8 |
| 95, 100 | Army tests | Army Captain and others | 2,093,287 | 1 |
| 99 | Eliminate the Threat | Four guardians | 74.1 million total | 8 |
| 100 | The Blood of the White Viper | ShinMoo, SoSo, BeakYung | 257 million total | 8 |

- **Cerberus:** Sunset Witch chain. Forty Dark Manes from Selene's Lions make the Call of Hell, used at the Jupiter Temple. Reward 28,300 XP and a Cry of Peace (+30 % damage, 3 h).
- **Ivy:** General Ratchel, Constantinople. Three signs from sentry leaders (Amphitheatre, Cleopatra's Gate, Haran's Tower) summoned by a lent horn, plus the Punisher's Blood, make the Key of Sign, used at the Evil Order Fortress watch tower. Reward 148,000 XP and 20 Memories of Red Hair (each fills berserk).
- **Goria:** seven quests from Shahad, Samarkand. The Big Drum is beaten at the Huns' garrison and weakens Goria; Shahad replaces a lost drum. Reward 159,500 XP and +400 HP and MP for 3 h.
- **Demon Shaitan:** seven parts from Isan, Mt. Roc. Part five gathers seven grasses with Essence of the Roc Mountain (from giant Rockies, can fail), in the order Brain, Eye, Heart, Wing, Claw, Beak, Tail; another order spoils it. The leader then talks to Shifle. Over 28 million XP in total, and +20 % HP and MP for 3 h at the end.
- **Tomb generals:** Miaoryeong's false head at the statue on Qin-Shi floor 1. In sequence: Hyun 6,196,043; Bi 6,794,561; Ho 7,005,004; Jin 7,221,147 HP. Reward 4,173,000 XP.
- **Snake generals:** for Jinjin, an explosive stone in floor 3's central cave. Ki, Jung, Yul, Hew at 7,242,389 HP each. Reward 6,000,100 XP and three advanced resurrection scrolls.
- **Four guardians:** General Sonhyeon, Jangan, sends the party. JeonUk 22,052,265; YumJae 16,793,318; TaeHo 17,604,232; SoHaow 17,604,232 HP, in that order. Reward 6,200,100 XP and five weapon elixirs.
- **Army tests:** solo at 95 and 100. Beat the captain within ten minutes, or survive for ten.

### Qin-Shi Tomb

Source: [Qin-Shi](https://srocodex.com/mechanics/qin-shi)

| Floor | Levels | Generals (Unique 2) | Notes |
| ---: | --- | --- | --- |
| 1 | 81–85 | Hyun | Tomb army and tombstones; quest Merchant Thief |
| 2 | 86–90 | Bi, Ho, Jin | Door maze; about twenty doors are one-way |
| 3 | 90–95 | Ki, Jung, Yul, Hew | Snakes, beetles; four corner doors to floor 4 |
| 4 | 96–99 | none | Snake court, Tomb Snake Lord at 99; gate to ShinMoo |

- Generals return 30–60 min after death.
- Traps Goon, Tae, Le, Jin, Son and Kam: level 85 on floors 1–2, 95 on floors 3–4.
- Floor 6 doors lead out to floors 1–4 only.

### Medusa (BeakYung the White Viper)

Source: [Medusa](https://srocodex.com/mechanics/medusa)

- Floor 5: ShinMoo, level 100, 46,091,779 HP, with guardians JeonUk (north), YumJae (south), TaeHo (west), SoHaow (east).
- Floor 6: SoSo (east), level 100, 27,655,068 HP; Snake General Ki (south); Tomb Bug (west); BeakYung (north).
- The lowest floors open twice a day for ten minutes.
- BeakYung: level 100, 183,535,199 HP, defence 2,258 physical and 3,828 magical, stationary, sight 35 m.
- Chain at 98–100: Sochil's Favor → cures from Yangyun fail → search with Leebaek → WalYoung → The Blood of the White Viper (once): beat ShinMoo, then SoSo, whose death opens a rift that teleports after 50 s. Reward 6,740,100 XP and a degree 10 ring (Shine Tiger's Eye, Chinese; Lepus Amber, European). Then Neutralize the Poison: 4,865,100 XP and 10,000 skill XP.
- One party of up to eight at a time, started by the leader, with a time limit and warnings at ten and five minutes.
- Petrify: eight-second wind-up, up to one minute; a party member can break it by attacking the victim.
- She repeatedly summons one or two each of Tomb Snake Women, Ladies, Demons, Devils, Workers and Masters. SoSo summons the same, one at a time. One attack reaches 30 m.

| Boss | Drops |
| --- | --- |
| BeakYung | Broken Orb 36 %, accessary 34 %, Tomb Snake's spirit 34 %, Giant Tail 32 %, Scale 30 % |
| SoSo | Nail 3.8 %, accessary 3.5 %, SoHaow's scale 2.8 % |
| ShinMoo | Shinmoo 40 %, Voucher of promise 35 %, Energy of Fire 33 %, Broken black spear 31 %, Energy of evil fire 27 % |

### Roc

Source: [Roc](https://srocodex.com/mechanics/roc)

**Key of Bloodline**, repeatable chain from Village Chief Bukra at level 90: Test of village chief (vouchers from a Paeders scout and a Black-eagle commander, lithography from Slave Jabur); Preparation of material 1 (red and blue spirit stones, Wing tribe); Preparation of material 2 (seven Guardian Rockies, one per small peak). It also gives one Proof of Alliance each: Recovery, Combat, Revival.

**Sequence:**

1. The Gate of the Ruler opens weekly at 15:30 server time for ten minutes, with open and close notices. Needs the key, level 80–102 and no job suit. Up to 150 players.
2. Demon Shaitan, level 100, 21,328,317 HP. The way up opens where he dies.
3. Eight Seal Stones, 6,054,980 HP each. The first calls another Demon Shaitan, the other seven a Wingtribe Knight each (level 100, 10,664,158 HP).
4. Deadline one hour after the gate opens. If a seal remains, everyone returns to the mountain gate.
5. When all seals and guardians are dead, Roc arrives in ten minutes.

**Roc:** level 100, 1,451,891,045 HP, defence 2,052 physical and 3,283 magical, body 15 m. Immune to freeze, frostbite, sleep, slow, fear, short sight, petrify, stun and confusion. Resists burn, shock, poison and zombie 91 %; root, bleed and darkness 50 %.

- Nine skills, including an earthquake, wind gust, panic shout draining HP and MP, two stuns, and Breath of Lightning (five-second wind-up, 50 m, rare).
- Summons 20 Wingtribe Dukes (level 100), 10 Rocky Javanis with Rocky Malik, and Devil Shaitan (level 100, 114,709,499 HP).
- Spirits Undine, Salamander, Sylph and Gnome: level 100, 18,436,712 HP each. Every five minutes it recalls them so three of four are present.

| Time after Roc appears | Event |
| --- | --- |
| 30, 45, 50, 55, 57, 59 min | Berserk warning |
| 1 h | Berserk, cast once |
| 1 h 30, 2 h, 2 h 30, 3 h | Berserk notice only |
| 3 h, 3 h 15, 3 h 20, 3 h 25, 3 h 27, 3 h 29 | Departure warning |
| 3 h 30 | Roc leaves |

After its death an exit appears, and players are sent out after 30 minutes.

**Drops:** three Roc set pieces every time (degree 10, level 98, drawn evenly from 72); one or two each of Roc's claw, Blue Feather and Red Feather; five or six each of Dodging, Hit, Moving Speed and Trigger scrolls.

| Bring | To | For |
| --- | --- | --- |
| Roc's claw | Blacksmith Soboi | Level 10 magic stone of Sharpness |
| Roc's Blue Feather | Gonishya | Level 10 IronShield |
| Roc's Red Feather | Mamoje | Level 10 Guardian |
| Devil spirit (Devil Shaitan) | Pahap | Level 10 Devil |
| Undine, Salamander, Sylph, Gnome Spirit | Pahap | Level 10 Abyss, Incandescence, Sorrow, IronHeard (quests 381–384) |
| 7 Proofs (Recovery) | Salrihan | 5 Recovery Essences: 100 % HP and MP |
| 10 Proofs (Combat) | Anashya | 3 Combat Essences: +30 % hit and parry rate |
| 15 Proofs (Revival) | Bukra | 1 Light Revival Essence: returns half the lost XP |

### Egypt

Source: [Egypt](https://srocodex.com/mechanics/egypt)

**Pharaoh's tomb:** party of up to 8, level 100+, private instance, 2 hours, 2 entries (more with premium tickets). No job clothes, horse or trade animal.

| Boss level | Novice | Expert | Master |
| --- | ---: | ---: | ---: |
| Sphinx | 101 | 104 | 107 |
| Sekhmet | 102 | 105 | 108 |
| Nephthys | 103 | 106 | 109 |
| Horus | 104 | 107 | 110 |
| Osiris | 105 | 108 | 110 |

HP from Novice to Master: Sphinx 8.2 to 32.5 million, Osiris 13 to 48.3 million.

**Job Temple:** job clothes required, level 105+. The first hall has level 105–110 monsters. Halls open in pairs for two hours; a visit lasts 90 minutes, then exits to the first hall.

| Halls | Opens (server time) |
| --- | --- |
| Selket, Neith | 11:00, 16:00 |
| Anubis, Isis | 13:00, 19:00 |
| Haroeris, Seth | 15:00, 20:00 |

| God | Level | HP | Guards |
| --- | ---: | ---: | --- |
| Selket | 105 | 57.7 million | Selchions |
| Neith | 106 | 59.3 million | Harmeths |
| Anubis (two) | 107 | 94.1 million | Priests of Healing, Authority, Defence |
| Isis | 108 | 96.7 million | Priests of Flames, Gale |
| Haroeris | 109 | 244.9 million | Departed souls |
| Seth | 110 | 236.4 million | Departed souls |

Seth is reached through Haroeris's hall, limited to 32 people. Seth stands on a raised floor within reach of arrows and spells.

### Jupiter Temple

Source: [Jupiter Temple](https://srocodex.com/mechanics/jupiter-temple)

Levels 111–120. Present but disabled in the source files, which also hold no drops for it. Route: Jupiter Temple building in Eastern Europe → Dimensional Rift → Mirror Dimension (111 in the south to 120 in the north, respawn 6–15 s, one in ten a champion) → entrance.

Rules: up to 8 players, 3 hours, 3 entries, closes after 10 minutes empty, private copy, no mounts, trade animals or job suit. Beginner allows solo and respawns after 12–60 s. Intermediate and Advanced need a party and do not respawn.

| Dungeon | Intermediate | Advanced |
| --- | --- | --- |
| Hall of Worship | The Earth | The Earth, Yuno, Jupiter |
| Zealots Hideout | Zielkiaxe | Zielkiaxe, Babilion, Baal |

- **Hall, Intermediate** (111–113, about 270 monsters): Natal opens the courtyard, 20 → south-west 22, west 45 → garden 55 (appear on entry) → south-east 22, east 45 → north-east 14 (on entry) → Leon → Great Temple 46 → portal → The Earth with 12. Ordinary halls hold mostly champions and elites with 46,000–61,000 HP.
- **Hall, Advanced** (113–115): The Earth first, with 10 → Great Temple 48, golden doors 28 → east 36 and 48 → portal → Yuno with 10 → garden and west 28, 36, 51 → portal → Jupiter with 21.
- **Hideout** (116–120): 24 doors in a ring; rooms fill on entry. Intermediate: Bolt opens the first door, twenty groups later Zielkiaxe with 30. Advanced: Zielkiaxe at the entrance, the ring in reverse to Babilion with 31, then Baal appears.

| Boss | Level | HP | Defence physical / magical |
| --- | ---: | ---: | ---: |
| The Earth, Intermediate | 115 | 15,907,229 | 2,650 / 4,007 |
| The Earth, Advanced | | 18,028,193 | 2,650 / 4,007 |
| Yuno | 115 | 24,168,318 | 2,505 / 4,240 |
| Jupiter | 120 | 40,116,151 | 2,882 / 4,875 |
| Zielkiaxe | 118 | 26.2 million (Advanced 31.4) | |
| Babilion | | 40.1 million | |
| Baal | 120 | 55,404,408 | |

The gods are passive until attacked and call helpers. Yuno reaches 10–20 m, Jupiter 15 m, The Earth is melee.

### Forgotten World

Source: [Forgotten World](https://srocodex.com/mechanics/forgotten-world)

| Place | Levels | Stars | Party |
| --- | --- | --- | --- |
| Togui Village | 35–50, 51–60, 61–70 | 1–2 | 4 |
| Flame Mountain | 71–80, 81–90 | 1–4 | 4 (1–2★), 8 (3–4★) |
| Shipwreck, The Green Abyss | 91–100 | 1–4 | same |
| Shipwreck, The Sea of Resentment | 101–110 | 1–4 | same |

**Entry**

1. Killing an ordinary monster in range has a 0.1 % chance to spawn a stationary Dimension Pillar.
2. Attacking the pillar calls five to seven Envy (a pack of four to six, plus one).
3. Each Envy can drop a hole: 1★ 30 %, 2★ 20 %, 3★ 20 %, 4★ 10 % (no 3–4★ in Togui).

| Range | Player level | Pillar HP | Envy level | Envy HP |
| --- | --- | ---: | ---: | ---: |
| Togui 35–50 | 35–57 | 1,940 | 40 | 5,561 |
| Togui 51–60 | 47–67 | 7,698 | 55 | 10,784 |
| Togui 61–70 | 57–77 | 12,184 | 65 | 16,731 |
| Flame 71–80 | 67–87 | 17,785 | 75 | 24,157 |
| Flame 81–90 | 77–97 | 26,136 | 85 | 34,154 |
| Shipwreck 91–100 | 77–107 | 36,494 | 95 | 52,332 |
| Shipwreck 101–110 | 97–117 | 57,615 | 105 | 82,978 |

- A hole is used by a party member in a town, expires after 24 hours unused, has its own reuse wait, and opens a gate showing place, levels, stars, party master and time left.
- Only characters inside the level range enter. Duration 2 hours; closed after ten minutes empty. Five minutes between dungeons (one second with a Free Entrance Ticket, which does not reset the hole's wait).
- Entry refused while dead, in combat, mounted, trading, at a stall, on a moving quest, in job or PvP clothes, during guild or fortress war, or while in another instance.
- No respawns. An area must be fully cleared before the next opens. Leave by the Dungeon Exit after the boss. Two optional Treasure Boxes share the boss's talisman rate.

**Togui Village**

- Field: four groups. Clearing 1, 2 and 4 brings Envy to camps 1, 2 and 3; clearing 3 opens big gate 3. The last group has its own General and Captain.
- Camp 1: Envy → 9 Toghi Warriors + 9 Togui Soldiers → 24 Toguis and small gates → Togui General → big gate 1.
- Camp 2: Envy → 9 Toguis + 9 Fighters → 24 Toguis → Togui Captain → big gate 2.
- Camp 3: Envy → 6 Boomers + 6 Dolls + 6 Magicians → 24 Toguis → Togui Elder.
- Toguis are ordinary at 1★ and champions at 2★.

| HP | 1★ | 2★ |
| --- | ---: | ---: |
| General, Captain 35–50 | 143,131 | 304,119 |
| General, Captain 51–60 | 257,926 | 489,931 |
| General, Captain 61–70 | 407,745 | 754,812 |
| Elder 35–50 | 1,275,761 | 2,702,114 |
| Elder 51–60 | 2,287,684 | 4,339,138 |
| Elder 61–70 | 3,607,078 | 6,671,086 |

**Flame Mountain**

Four areas, each ending in a hall: clear the area → Envy → two barriers and two groups of six → next two barriers and a mid-boss with six guards → door to the next area, or the Flame Cow King in hall 4. Party recall pillars stand at the entrance, in halls 1–3 and at the turn in area 4.

| Hall | Groups | Mid-boss |
| ---: | --- | --- |
| 1 | 6 Flame Archers, 6 Salamanders | Flame Captain + 6 Flame Masters |
| 2 | 6 Salamanders, 6 Ghosts | Adjutant Honghaea + 6 Flame Witches |
| 3 | 6 Giants, 6 Ghosts | Flame Captain + 6 Flame Gigantes |
| 4 | 6 Giants, 6 Archers | Adjutant Honghaea + 6 Flame Gigantes |

| | 1★ | 2★ | 3★ | 4★ |
| --- | ---: | ---: | ---: | ---: |
| Monsters (71–80) | 71–73 ordinary | 74–76 champion | 74–76 elite | 77–79 elite |
| Flame Captain | 471,374 | 778,953 | 2,077,209 | 3,142,325 |
| Adjutant Honghaea | 615,183 | 1,017,408 | 2,713,089 | 4,107,290 |
| Cow King 71–80 | 4,713,740 | 7,789,534 | 10,386,045 | 15,235,513 |
| Cow King 81–90 | 6,675,049 | 10,981,073 | 14,641,430 | 21,387,770 |

At 4★ groups of four become six and groups of six become nine.

**Shipwreck hold (1–2★)**

- Wreck 1: crew → 6 Ghost Seirens + 6 Marauders → Envy → Ghost Beast + 6 Wrecks → first door, and a Ghost Curse beside a random member.
- Wreck 2: crew → 6 Commanders + 6 Marauders → Envy → 6 Specters + Ghost Beast → second door.
- Wreck 3: crew → Ghost Gultton + 6 King Nippers → Envy → Ghost Sereness + 6 Seirens.

**Shipwreck deck (3–4★)**

- The first Envy opens the purple gate and puts a Ghost Curse beside its killer. Clearing the two crews brings Envy 1 and Envy 2.
- Envy 1 → 12 Marauders → 6 Wrecks + 6 Seirens → 6 Specters + Ghost Beast → orange gates.
- Envy 2 → 12 King Nippers → 6 Commanders + 6 Pirates → 6 Specters + Ghost Gultton → blue gates, and Beast, Gultton and Sereness appear together.
- The Ghost Curse is optional in both layouts.

| HP | 1★ | 2★ | 3★ | 4★ |
| --- | ---: | ---: | ---: | ---: |
| Beast, Gultton 91–100 | 1,130,727 | 1,981,689 | 5,284,504 | 8,399,751 |
| Beast, Gultton 101–110 | 1,828,557 | 3,114,231 | 8,304,616 | 12,891,122 |
| Sereness 91–100 | 11,307,269 | 19,816,890 | 26,422,520 | 40,726,064 |
| Sereness 101–110 | 18,285,574 | 31,142,310 | 41,523,079 | 62,502,412 |
| Curse 91–100 | 9,783,202 | 17,138,361 | 22,851,148 | 35,208,464 |
| Curse 101–110 | 15,801,746 | 26,904,985 | 35,873,314 | 53,985,442 |

**Talismans.** Only the last boss and the two Treasure Boxes drop them; a drop gives as many as the dungeon has stars. No ordinary gear drops.

| Place | 1–2★ | 3–4★ |
| --- | ---: | ---: |
| Togui 35–50 / 51–60 / 61–70 | 15 / 30 / 60 % | |
| Flame 71–80 | 7 % | 14 % |
| Flame 81–90 | 15 % | 28 % |
| Green Abyss | 20 % | 40 % |
| Sea of Resentment | 5.5 % | 11 % |

| Collection | 20 % each | 10 % each | 5 % each |
| --- | --- | --- | --- |
| Phantom of the Crimson Blood (Togui) | Red tears, Western Scriptures, Togui mask | Red talisman, Puppet, Dull kitchen knife | Spell paper, Elder staff |
| The Burning Abyss (Flame) | Fire flower, Horned cattle, Flame of oblivion | Flame paper, Hearthstone flame, Enchantress necklace | Honghaeah armor, Fire dragon sword |
| The Green Abyss | Silver pendant, Cobalt emerald, Logbook | Love letter, Portrait of a Woman, Jewelry box | Diamond watch, Mermaid's tears |
| The Sea of Resentment | Broken key, Large tong, Phantom harp | Evil's heart, Vindictive spirit's bead, Hook hand | Commander's patch, Sereness's tears |

One-time reward, one weapon chosen from fourteen types:

| Collection | NPC | Quest levels | Weapon |
| --- | --- | --- | --- |
| Crimson Blood | Asaman, Hotan | 35–60 | Degree 8 Sun (level 64) |
| Burning Abyss | Ahmok, Hotan | 71–90 | Degree 9 Sun (level 76) |
| Green Abyss | Musai, Hotan | 91–100 | Degree 10 Moon (level 90) |
| Sea of Resentment | Governor Senmute | 101–110 | Degree 11 Nova, Set A (level 101) |

Ghost Sereness (101–110) can also drop a Set A shield (0.13 % at 1★ to 0.57 % at 4★) or a Set B weapon (0.016 % to 0.057 %).

## 11 Travel and weather

### Teleports

Source: [teleports](https://srocodex.com/mechanics/teleports)

| Route (both ways) | Gold | Level |
| --- | ---: | --- |
| Jangan – Donwhang – Hotan – Samarkand – Constantinople, each step | 5,000 | |
| Hotan – Alexandria (North or South) | 30,000 | 95, none on return |
| Jangan – Alexandria (North or South) | 40,000 | 95, none on return |
| Ferries: China's east and west rivers; Tarim from Hotan, north and south | 500 | |
| Tunnels: Central Asia – Taklamakan, north and south | 500 | |
| Airships: Karakoram, Mt. Roc and Central Asia; Mt. Roc – Asia Minor | 500 | |
| Ships: Eastern Europe – Droa or Sigia | 500 | |
| Ships to Paros Lighthouse from Eastern Europe, Droa or Sigia | 5,000 | 95, none on return |

| Return scroll | Time | Price |
| --- | ---: | --- |
| Return Scroll | 30 s | 5,000 |
| Special Return Scroll | 15 s | 10,000 |
| Instant Return Scroll | 5 s | Item Mall |
| Beginner Return Scroll | 30 s | Early quests |
| Thieves' den scroll | 5 min | 1,000 |

- "Designate as return point" at a town gate sets the destination for scrolls and for returning to town after death.
- Reverse Return Scroll: last return position, last death position, or a fixed map location.
- Friend Summoning works in either direction. Guild Member Summon needs the master of a level 5+ guild, in a town.
- Job suit, murderer status or a trade animal blocks town gates and return scrolls. Return scrolls also fail in a fortress during war. Ferries, tunnels and airships accept trade animals.
- Dungeon doors are free.

### Weather

Source: [weather](https://srocodex.com/mechanics/weather)

Cosmetic only and rolled by the server for a whole region at once.

| Region | Roll interval | Duration |
| --- | ---: | ---: |
| Karakoram (snow) | 30 min | 3–4 min |
| Mt. Roc | 42 min | 4 min |
| Jangan, Constantinople, Asia Minor, Samarkand | 53 min | 4–5 min |
| Hotan | 53 min | 2–3 min |
| Shipwreck | 70 min | 4–5 min |
| Alexandria | 70 min | 2–3 min |
| Donwhang | 70 min | 2 min |
| Road to the Tarim Basin | 105 min | 15 min |

Headline chances: snow 70 % in the Karakoram, rain 90 % at the shipwreck. Never rains in the Taklamakan. Rain starts within half a minute of a successful roll.

## 12 Jobs and pets

### Trading

Source: [jobs](https://srocodex.com/mechanics/jobs)

- Suits start at level 20 and determine the job while worn.
- Every good costs 383 gold at its origin. Sale price is `383 × rate` at the destination.
- Each 150–250 units sold (by good) lowers the rate 0.01. Every 10 minutes the stock drains by the same amount and the rate rises 0.01. It stays within the band. From base to top takes 30–40 steps, five to seven hours.
- Example: Jangan silk at Red Ground pays 2,849 at base (7.44), 3,002 at the top and 2,543 at the bottom, with 150 units a step.

| Origin | Trader | Goods | Best buyer, base (band) | Next best |
| --- | --- | --- | --- | --- |
| Jangan | Jodaesan | Silk, celadon vases | Red Ground 7.44 (6.64–7.84) | Salt Desert 7.40 |
| Bandit's Mountain Stronghold | Seopok | Tiger's eye, poplar, tiger leather | Red Ground 9.56 (8.76–9.96) | Salt Desert 9.50 |
| Donwhang | Leegak | Leather, saddles, horseshoes | Red Ground 6.68 (5.88–7.08) | Salt Desert 6.64 |
| Black Robber Den | Hounah | Brown pearl, silver and gold bars | Red Ground 8.65 (7.85–9.05) | Salt Desert 8.58 |
| Hotan | Sanmok | Nephrite, agate, crystal, jade | Red Ground 5.95 (5.15–6.35) | Salt Desert 5.90 |
| Niya Remains | Payi | Red sand, gold dust, treasure of Niya | Red Ground 8.08 (7.28–8.48) | Salt Desert 8.01 |
| Mt. Roc | Osaman | Wind seeds, feathers, pine | Red Ground 7.36 (6.56–7.76) | Salt Desert 7.27 |
| Samarkand | Toson | Wool, azure stone, spice, pomegranate | Red Ground 4.58 (4.03–4.98) | Jangan 4.53 |
| Constantinople | Tina | Linen, perfume, coral, pearl | Jangan 6.37 (5.57–6.77) | Bandit's 6.18 |
| Alexandria | Wasdi | Incense, marble | Jangan 6.64 (5.84–7.04) | Bandit's 6.45 |
| Salt Desert | Hujaan | Lily, silver goods | Jangan 7.40 (6.60–7.80) | Bandit's 7.21 |
| Red Ground | Kaella | Alabaster, skabera | Jangan 7.44 (6.64–7.84) | Bandit's 7.26 |

**Difficulty stars** (1–5) follow load relative to the level's maximum and do not change the price. NPC robbers: one or two at one star, about ten at full load, near the trader's level plus one per star. A thief carrying stolen goods meets NPC hunters.

### Horses and trade animals

Source: [pets](https://srocodex.com/mechanics/pets)

| Riding level | Horse | HP | Speed | Camel | HP | Speed |
| ---: | --- | ---: | ---: | --- | ---: | ---: |
| 10 | Red Horse | 983 | 9 m/s | Camel | 1,475 | 7 m/s |
| 30 | Shadow Horse | 2,544 | 9.5 m/s | Geonche Camel | 3,815 | 7.5 m/s |
| 45 | Dragon Horse | 5,388 | 10.5 m/s | Gangche Camel | 8,082 | 8 m/s |

| Trade level | Faster, 4.8 m/s | HP | Sturdier, 3.6 m/s | HP |
| ---: | --- | ---: | --- | ---: |
| 20 | Horse | 6,571 | Arabian camel | 13,141 |
| 30 | Thoroughbred | 12,428 | Bactrian camel | 24,857 |
| 45 | White Horse | 21,552 | Indian camel | 43,104 |
| 60 | Ironclad trade Horse | 35,500 | Fire ox | 71,000 |
| 75 | Silverclad trade Horse | 56,518 | Kunlun ox | 113,036 |

The Donkey, also level 20, is the smallest.

### Attack pets

Source: [pet fights](https://srocodex.com/mechanics/pet-fights)

Only the pet's level affects its strength. All kinds share one HP table. Damage is physical, single target, shown here for a Genie before defence:

| Level | HP | Blow |
| ---: | ---: | ---: |
| 1 | 360 | 23–25 |
| 20 | 2,517 | 165–193 |
| 40 | 6,858 | 504–590 |
| 60 | 14,823 | 1,226–1,435 |
| 80 | 28,908 | 2,668–3,126 |
| 100 | 53,184 | 5,427–6,359 |
| 110 | 71,065 | 7,599–8,906 |

| Kind | Interval at 80 | Damage against Genie |
| --- | ---: | ---: |
| Genie | 1.5 s | base |
| Three Footed Crow | 1.67 s | +11 % |
| Penguin | 1.8 s | +20 % |
| Kangaroo | 1.83 s | +22 % |
| Fox | 1.9 s | +27 % |
| Bear | 2 s | +33 % |
| Grey Wolf | 4 s | +4 % |

- Speed at 80: wolf 14.4 m/s, fox 9.8, most others 7.5, bear 6.8.
- Wolf stages: cub 1–39, Young 40–79, Strong 80–119, Iron 120–140 (94,227 HP at 120, 162,599 at 140).
- **XP:** the pet earns its own on top of the owner's, from their combined damage, using the pet's level for the gap. It needs no hit of its own. Its level costs match a player's.
- It cannot pass its owner's level: the bar fills and waits. Tables reach 140; the source server stops at 110.
- **Death:** 1 % of the level, max 100 kills (monster), or 0.2 %, max 20 kills (player). With a murderer owner 3 % and 1 %. No level loss. Grass of life revives it.
- **Hunger:** a full stomach lasts 8 h 20 min. Below 30 %, attack, defence, hit and parry rates halve.
- Recovers 1.6 % HP every 4 s while standing.
- Item Mall monster-shaped pets share the HP table; most hit harder and some have area, knockdown or stun attacks.

## 13 Arena and fortress

### Battle Arena

Source: [Battle Arena](https://srocodex.com/mechanics/battle-arena)

Occupy, Flag and Score, each in sizes 8, 16 and 32. Register with an Arena Manager. A party needs at least 4 players, a guild 9.

| Registration | Opens (server time) | Match | Length |
| --- | --- | --- | ---: |
| Random | Every half hour 9:30–12:30, and 15:30 | 5 min later | 10 min |
| Job | 13:00, 16:00 | 13:50, 16:50 | 25 min |
| Party | 14:30, 17:30 | 15:20, 18:20 | 25 min |
| Guild | 16:00 | 16:10 | 30 min |

XP, in kills of an ordinary same-level monster:

| Match | Win | Draw | Loss |
| --- | ---: | ---: | ---: |
| Occupy, Flag 8 / 16 / 32 | 20 / 25 / 30 | 7 / 8 / 10 | 3 / 4 / 5 |
| Score 8 / 16 / 32 | 15 / 20 / 25 | 5 / 7 / 8 | 3 / 3 / 4 |

Arena Coins: random or party 5 for a win, 1 otherwise; guild or job 7 and 2. The Arena Item Manager in Hotan sells sealed degree 9–10 accessories for gold and coins, for example a degree 9 Star earring at 180,000,000 gold and 400 coins.

### Fortress War

Source: [Fortress War](https://srocodex.com/mechanics/fortress-war)

Sign-up Monday to Friday. War on Wednesday 20:00–21:30 server time, with warnings half an hour before the start and end.

| Fortress | Clerk | Fee | Fighters | Guards | Barricades |
| --- | --- | ---: | ---: | ---: | ---: |
| Jangan | Jangan | 1,000,000 | 300 | 30 | 25 |
| Hotan | Hotan | 1,000,000 | 300 | 30 | 25 |
| Bandit | in Jangan | 500,000 | 200 | 15 | 20 |

- The owner's allies can only defend; others attack. No unregistered players or job suits. Allies and guild mates cannot hurt each other. Return scrolls fail.
- Flow: gate → all guard towers → one minute → Fortress Heart → the guild that breaks it becomes the holder → repeat. The holder at the end owns the fortress.
- Rams and catapults hit the gate only. Structures take damage only during war, from fortress hammers, axes or siege weapons, and from basic attacks only.

| Structure HP | Phase I | II | III | IV |
| --- | ---: | ---: | ---: | ---: |
| Gate, Heart: Jangan, Hotan | 936,000 | 1,104,000 | 1,400,000 | 1,632,000 |
| Gate, Heart: Bandit | 464,000 | 640,000 | 936,000 | 1,024,000 |
| Guard tower | 464,000 | 640,000 | 936,000 | 1,024,000 |
| Defence camp | 200,000 | 256,000 | 360,000 | 416,000 |
| Command post | 300,000 | | | |
| Barricade | 80,000 | | | |

- Towers gain fire, ice, lightning or darkness from phase II. One defender can mount a tower.
- Steel Fortress Hammer and Axe from level 42. Ram and Catapult at level 110, for engineers.
- Mercenaries: European warrior, rogue, wizard; Chinese Bicheon, Heuksal, Pacheon, cold, fire, lightning.
- Roles: 1 commander (guild chief), 4 deputies (command post, repair), 3 engineers. An owner guild adds administrators for structures and guards, production, and training; the last two save 15 % cost and time.
- A command post is the attackers' respawn point. Flags have 17,000 HP and a time limit.

| Clerk item | Gold | Effect |
| --- | ---: | --- |
| Command post manual | 500,000 | Respawn point |
| Obstacle manual | 20,000 | Barricade |
| Flag of Battle | 100,000 | Attack nearby |
| Flag of Defense | 100,000 | Defence nearby |
| Vibration Bomb | 30,000 | Knocks back up to eight, 50 % |
| Repair Tool (small) | 35,000 | Heart, towers, camps, gates |

| Kills | Rank | Blessing |
| ---: | --- | --- |
| 45 | Charging infantryman | +5 % attack rating, 10 min |
| 75 | Senior charging infantryman | +5 % attack and parry rating, 10 min |
| 135 | Chief of hundred-corps | Faster HP and MP recovery, 10 min |
| 210 | Chief of charging infantrymen | +10 % damage, 10 min |
| 300 | Elite guard | +10 % HP and damage, 10 min |
| 450 | Commander | +20 % HP, +10 % damage and more, 30 min |

Winner receives a summon scroll in guild storage (TaeSe for Jangan and Hotan, Hyeongcheon for Bandit), member skill XP, regional shop and gate tax, blessings, a forge and the Cave of Discipline.

| Blessing | Fortress | Gold | GP |
| --- | --- | ---: | ---: |
| 11 % physical damage | Jangan, Hotan | 700,000 | 1,800 |
| 11 % magical damage | Jangan, Hotan | 700,000 | 1,800 |
| 60 % attack rating | Jangan | 120,000 | 800 |
| 60 % parry rate | Hotan | 120,000 | 800 |
| 17 % damage absorbed | Bandit | 700,000 | 1,800 |
| 100 % movement speed | Bandit | 120,000 | 800 |

- **Cave of Discipline:** a copy of Donwhang cave floor 1 with uniques and elites. 600,000 gold and 3,000 GP, 30 people, twenty minutes, no final boss.
- An owner guild cannot disband or rename, and cannot change its chief during the war.

### Fortress forge

Source: [fortress smith](https://srocodex.com/mechanics/fortress-forge)

One order at a time. Cancelling refunds nothing. Finished items that do not fit stay with the smith. A production administrator saves 15 % gold and time.

| Item | Gold | GP | Time |
| --- | ---: | ---: | ---: |
| Vibration Bomb | 10,000 | 182 | 3 min |
| Repair Tool (small) | 11,667 | 213 | 4 min |
| Obstacle manual | 6,667 | 122 | 7 min |
| Repair Tool (medium) | 23,334 | 425 | 8 min |
| Flag of Battle | 33,334 | 477 | 11 min |
| Flag of Defense | 33,334 | 477 | 11 min |
| Repair Tool (large) | 40,000 | 572 | 12 min |
| Flag of Healing | 66,667 | 953 | 21 min |
| Dark Lizard | 5,400 | 36 | 2 h 10 min |
| Behemoth | 5,400 | 36 | 2 h 10 min |
| Gold platen of Hang-A | 1,500,000 | 6,819 | 7 h 30 min |
| TaeSe Summon scroll | 1,500,000 | 6,819 | 22 h |
| Hyeongcheon Summon scroll | 1,203,834 | 5,472 | 22 h |

- Jangan and Hotan make everything except Hyeongcheon. Bandit makes Hyeongcheon but not TaeSe, the platen, the large repair tool, Dark Lizard or Behemoth.
- Repair tools run 12 s and tick every 3 s: 1 %, 2 % or 3 % by size.
- With an administrator: Flag of Healing 56,667 gold and 18 min; TaeSe 1,275,000 gold and 18 h 42 min.

## 14 Guild and academy

Source: [guild and academy](https://srocodex.com/mechanics/guild-and-academy)

### Guild

Founding: level 20, 500,000 gold, no job suit, name of 2–12 letters. Managers: Leebaek (Jangan), Ryukang (Donwhang), Musai (Hotan), Gilt (Constantinople), Hapsa (Samarkand), Sennefer (Alexandria). GP comes from members donating SP.

| Level | Members | Gold | GP | Opens |
| ---: | ---: | ---: | ---: | --- |
| 1 | 15 | 500,000 | | Chat, notice |
| 2 | 20 | 3,000,000 | 5,400 | Storage |
| 3 | 25 | 9,000,000 | 50,400 | Shop |
| 4 | 35 | 15,000,000 | 135,000 | Extra mercenary abilities |
| 5 | 50 | 21,000,000 | 378,000 | |

- A mercenary holds two extra abilities; resetting costs 500,000 gold and 100,000 GP.
- Leaving blocks joining or founding for 3 days. Disbanding applies that to the leader only and deletes storage and GP. No disbanding during a war. The leader must hand over or disband.
- **Union:** both guilds level 2+, at most 8 guilds, only the leading guild invites, one union each. Chat is by granted right. It has its own emblem.
- **Guild war:** needs acceptance. Each side stakes up to 500 million gold. No PK points; deaths cost the normal player-kill XP.

### Academy

| Highest level reached | Role | Limit |
| --- | --- | ---: |
| 60+ | Guardian (founder) | 1 |
| 40–59 | Assistant | 2 |
| Below 40 | Apprentice | 5 |

- Founding: level 60, 100,000 gold, no job suit.
- An apprentice can graduate at 40; from 41 the guardian can graduate them. The graduate rates the academy −3 to +5, counted only if they joined at level 30 or lower.
- **XP buff:** a solo kill stores 10 points, a shared kill its share, maximum 30 a kill. It fills for 24 hours from the first kill and can be handed over from 1 hour after it while the guardian is online. The apprentice gets 80 %, the guardian 20 %. While active, each kill gives +10 % XP and skill XP and uses 10 points, for up to 24 hours. Apprentices hold 1 buff, guardians 5 (one active). It ends at level 40.
- **Honor per graduate:** guardian `40 − joining level`; each assistant a tenth, rounded down. Joined at 1: 39 and 3; 10: 30 and 3; 20: 20 and 2; 30: 10 and 1; 31+: 0.
- An assistant who leaves loses 10 honor. Graduating (from 60) or being banned costs none.

| Honor rank | Places | Buff, 16 h |
| --- | --- | --- |
| Crown | 1–5 | Berserk fills faster |
| Gold | 6–15 | +5 % damage dealt, −5 % taken |
| Silver | 16–30 | +20 % movement |
| Copper | 31–50 | +10 % attack rate |

Higher ranks include all lower buffs. Needs at least 10 evaluation points. Recalculated at server midnight.

| Restriction | Time |
| --- | --- |
| Leaving or being banned after joining | not in the first 24 h |
| Rejoining after leaving | 24 h apprentice, 72 h assistant |
| Recruiting after a ban | 24 h |
| Disbanding after founding | not in the first 7 days |
| Founding after disbanding | 7 days |

Disbanding erases the guardian's honor points and grade; assistants keep theirs.

## 15 Glossary

Sources: [glossary](https://srocodex.com/mechanics/glossary), [true or myth](https://srocodex.com/mechanics/myths) (its rulings are folded into the sections above)

| Term | Meaning |
| --- | --- |
| Aggro | Monster threat or attention |
| Balance | How well STR or INT fits the level, up to ×1.2 damage |
| Blues | Blue magic options on gear |
| Cap | Server maximum level |
| CH / EU | Chinese / European |
| Degree | Equipment tier |
| Force | Chinese healing mastery, or loosely any Chinese magic mastery |
| GP | Guild points, bought with members' SP |
| Grain / herb | Percentage potion / flat potion |
| Hybrid | Build with both STR and INT |
| Imbue | Temporary weapon element |
| Nest | Monster spawn point |
| Nova / Egypt | Sealed degree 11 gear |
| Pill | Status cure: universal (elemental) or purification (others) |
| Plus | Enhancement level from elixirs |
| SoX | Seal of Star, Moon or Sun |
| SP | Skill points |
| Unique | Named boss |

## 16 Check before use

Points where the source contradicts itself, or where its claim matters to current server work:

- **Recovery options.** The source says HP and MP recovery percentages do nothing for players on its server. That conflicts with implementing avatar recovery bonuses, and with its own fortress rank that grants faster recovery. Settle it with the official client.
- **Speed-buff replacement.** One article says a second family buff is refused, but a new speed buff suspends the old one.
- **Petrify.** One article says only time or death ends it; the Medusa article says a party member can break it by attacking the victim.
- **Miss.** The damage article says nothing misses. Two others mention missed hits in passing.
- **Weather.** One article gives two sets of durations, and says both that consecutive showers cannot happen and that they are common in Jangan.
- **Frozen example.** 23.3 s at 0.1 s a point implies a strength near 233, not the stated 236–240.
- **Forgotten World, Shipwreck 91–100.** The player window is listed as 77–107. Other rows use about ten levels below the minimum, which would be 87.
- **Schedules** (arena, fortress, Job Temple, Roc) are that server's settings.
- **Jupiter Temple** and levels above 110 are outside the source's normal cap.

Not included: the site's database pages (about 9,300 items, 27,000 skill pages, 1,000 monsters, 700 quests, NPCs), its player tutorials and its interactive calculators.
