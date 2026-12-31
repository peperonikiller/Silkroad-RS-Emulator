# Which skill a monster uses

No switch, no migration. A restart of the agent is enough.

Every monster has up to ten skills in the character data (columns 83 to 92). Until 30 December ordinary monsters only used the first one that does damage. So the second and later ones never came: poison, burning, frost, stun, long range and area attacks. Rats of the Rusty Rat event were the only exception (`RatCombo`).

## Rules

New monsters wait five seconds before acquiring nearby players or combat pets by sight. The first eligible scan runs at or after that deadline, normally within 250 ms. This is an owner-requested server rule. The delay belongs to the spawn and does not restart when a player enters range. Attacking a monster can provoke it immediately. Existing combat, scripted targets and fortress guards keep their usual behavior.

| Rule | Status |
| --- | --- |
| Eligible damage and support skills share the draw | Local selection policy. The available skill IDs come from each character row |
| Column 66 of the skill data is the chance. Mostly all skills of a monster have 100, others for example 100 and 10, or 200, 50 and 25 | Local interpretation of the recorded numbers as weights in one draw. Pairs such as 60 and 40 add up to 100, others do not |
| A skill with chance 0 never comes this way, unless no attack of the monster has a chance. Pandora (26873) is the only such monster and uses its one attack | Local. Boss summon thresholds are handled separately by `game/unique.rs` |
| The choice is made once per blow and kept while the monster walks up, because the range depends on it | Local |
| A monster that cannot walk (rooted) chooses again when the target is out of range | Local |

## Healing after a fight

Set by the owner on 31 December. It holds for every monster that walks home, also uniques and fortress guards.

- A monster whose enemies are dead, hidden or out of its area goes home with the health it has left.
- For 30 seconds at home nothing comes back. Then the missing health returns evenly within a minute, in steps of a second. Everybody around sees the bar grow (`3057`).
- It wanders and attacks as usual meanwhile. When it gets an enemy or takes damage, the healing stops. The next one starts with 30 seconds at home again.
- Back home it hates nobody any more. The shares of the damage stay until it has full health, so somebody who comes back or takes over does not lose or steal the kill. This part is a local choice.

## Support and reuse in 1.696

### What the tables show

Columns below start at zero. I joined enabled `MOB_` rows in indexed CharacterData files (ID 1, rarity 15, skills 83–92) to indexed SkillData (ID 1, group 2, cast 12, duration 13, cooldown 14, target flags 26–33, weight 66, parameters from 69). Counts describe references in the tables. They include event and quest rows, even if no spawn uses them.

| Base rarity | Rows | With timed strengthening | With direct HP healing |
| --- | ---: | ---: | ---: |
| Ordinary (0) | 7,240 | 45 | 6 |
| Champion (1) | 124 | 8 | 4 |
| Giant (4) | 1 | 0 | 0 |
| Unique (3) | 682 | 17 | 0 |
| Unique (8) | 97 | 31 | 1 |
| Elite (6) | 136 | 6 | 5 |
| Strong (7) | 111 | 4 | 0 |

The single base giant is tombstone 23475. A runtime promotion to champion or giant retains the base character ID and skill list. The support columns can overlap. The 117 distinct candidate skills all have group zero. 74 buffs have SELF, 28 buffs and 15 direct heals have SELF and ALLY. The area rows carry `efr` with origin 1 and shape 7. Column 68 alone also finds traps and misses direct heals.

Examples include Ivy 10522 (`dura` 60000, `dru` 20/0, `defp` 31/50), Snake Woman 10618 (7500 HP) and 10619 (10000 ms, both attack values 30), and Flame Witch 32482 (50 percent HP). White Snake 10724 has a 658 ms cast, a 675 ms action and 10000 ms cooldown. No confirmed cast-health threshold was found. The `heal` percentage determines the amount restored. The meaning of `mscc` remains unknown.

### Local choices pending official comparison

- While fighting, draw one eligible support or damage skill with the existing relative weights. Ignore zero weight. Keep the opponent through support and recovery. Ordinary spawns, monster summons, test, quest and winter spawns use this path. Player-owned entities, guards, caravans, ambushes, team events and the special rat rotation keep their separate logic.
- Reuse is per living caster and skill ID. Start the column 14 timer at release, alongside normal action recovery. Retargeting cannot clear it. Exclude unavailable skills before the draw. If none are ready, keep the goal and retry within 250 ms or at an earlier cooldown deadline. No new global cooldown or additional column 15 delay.
- Announce support with B070 on the caster and apply it at the start of the animation. Use the same recovery pacing as an ordinary blow. A caster with the same buff active skips that skill. Skip recipients already carrying the same effect. Give each zero-group buff a distinct local replacement key so unrelated buffs coexist. Use the normal buff token, replacement and expiry path.
- SELF is required. ALLY plus the supported area shape adds visible living wild monsters on the same map copy, outside town, with the existing dungeon separation check. Treat those monsters as allies without requiring the same species. Read the size as a radius in world units and the count as a recipient cap including the caster, at most eight. Buff the caster first then the nearest eligible monsters. For healing order by lowest HP fraction. Break ties by entity ID.
- Apply existing combat modifiers for `dru`, `defp`, `hr`, `cr` and `dmgr`. Interpret `defr` as physical and magical defense percentages. Count critical bonuses as points on the monster's existing physical roll. Use flat HP plus the stated percentage of maximum HP, subject to existing healing modifiers and capped at missing HP. No HP threshold gates casting, even at full health. Ignore unknown `mscc` values. Do not infer healing or strengthening from summons, periodic damage, cures or enemy traps.

### Official checks pending

1. Fight Ivy (14778) with a second observer. Watch 10522 apply only to Ivy, persist across normal attacks and expire after 60 seconds. Compare incoming physical damage and defense before and during the effect.
2. Engage Snake Woman (14809) near wounded monsters. Check 10618 and 10619 within 100 units and just outside. Expect at most five recipients, no healing past maximum, no player benefit and no loss of the hostile target. Compare with champion soldier 23480 using 30632.
3. Fight White Snake (14839) and change its target between players. Time successive 10724 starts on that same monster. They should be at least ten seconds apart while other attacks continue. Compare two separate spawns.
4. Compare a promoted giant and its ordinary base with the same character ID. Expect the same available skills. Verify that a late observer sees the buff and its removal.

## Earlier official check of damaging skills

30 December, Camel Spiders (32777) in region 19004, level 103: the web attack and the poison appear between the bites. The player gets the icon and the text for poison. A small Universal Pill ends it ("Poisoned status has ended"), and the next poison comes again. A second player who arrives later sees the poisoned one in green, and sees the effect of the pill.

A monster keeps its target while all its attacks cool down. This also holds for guards of a fortress or a key, robbers and the monsters of Styria, which use no support skills.
