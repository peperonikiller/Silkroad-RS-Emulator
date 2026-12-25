# Skills, party support and Egypt quests

Local client and server, December 22, 2026. This report covers the 1.696 data installed here. The F10 mall is still reserved for a later pass.

## Movement during buffs

The 1.696 data has 32 sustained Grass Walk ranks in groups 260, 262 and 769. Their Lightning movement skill codes and speed modifier identify them at runtime. The agent keeps the active movement goal and its queue when the cast succeeds and sends the speed change to the caster and observers. The 20 teleport ranks in groups 261 and 768 still use their own destination. Ordinary support casts such as Concentration still stop the caster. Rejections leave travel unchanged.

To verify, start a long run, activate Grass Walk and then use Concentration before arrival without clicking the ground again. On the disposable two-connection server, Grass Walk rank 113 and the highest ranks 1286, 1308 and 19655 all preserved travel. Both connections saw the skill and speed increase, followed by the stop on skill 119. The automated pack check is `packed_grass_walk_speed_ranks_keep_moving`. Visual comparison with the official client is pending.

## Using the Rust client

- Select another player in the world or select a party member by name, then use a compatible skill. Select a fallen player for resurrection. Escape clears the target. A ground skill takes a second click on terrain.
- A prepared support spell waits for release before playing its impact. An interrupted cast clears pending cues. The server rechecks life state, group membership, range and visibility where required before applying the effect. The revival offer expires after 30 seconds and can be answered once.
- The status strip shows up to 12 timed icons. Open the full status list for additional pages. Timers reuse server tokens and remaining time after a world reset. A fresh login still depends on what the server persists for each effect.
- Speed drugs, including Drug of Typhoon, use their rank-specific effects. The packed running effect supplies the green ring and the local green light. Check the effect when moving, standing, teleporting and after expiry.
- Options → Audio controls the skill effect volume. The default is 60%. Playback uses a bounded audio worker with distance attenuation. Casting, impact, weapon, defense and critical sounds use the Media tables and WAVs in Data.
- The Actions window can toggle sitting and request the player's consignments. Chat supports `/sit`, `/walk`, `/run` and `/trades on` or `/trades off`. The trade preference is per session. The server currently returns an empty consignment list. Selling through that system remains unfinished.

## Packed skill coverage

The test loads all active ranks exposed by the skill book. Counts overlap. A rank can combine a particle, a model, a weapon trail and audio.

| Check | Result |
| --- | ---: |
| Active player skill ranks | 5,941 |
| Ranks with a direct visual cue | 5,902 |
| Ranks with at least one drawable particle assignment | 5,370 |
| Ranks with a skill sound or attack weapon assignment | 5,884 |
| Decoded textures and meshes in the effect library | 655 and 168 |
| Decoded WAV files and sound sets | 324 and 1,008 |
| Animation clips sampled across four rigs | 440 |

Every particle entry in the tested effect library had a drawable layer. Some missing textures use related variants from the installed pack. Where the animation has no hit timing, the multi-hit fallback interval is 160 ms. Server releases and confirmed hits remain authoritative. These tests establish data coverage. Visual appearance, timing and audible playback still need comparison in play.

The 39 ranks without a direct visual assignment are Rogue hiding A–C, Bard dance with music A, two Warlock spell families, and the trade pocket, pipe and bugle families. The 57 without a skill sound or attack weapon assignment are the four Chinese Water physical and magical families, the sword, spear and bow damage-divide families, Bard dance with music A and the same two Warlock families. Some rows specify no effect. Check the official presentation before adding more fallbacks.

## Server behavior and regression coverage

Party healing prioritizes injured eligible characters and respects the target cap and secondary scaling. Periodic heals stop with their originating buff. Tests exercise the eight-target Cleric heal, Bard speed, cancellation and replacement, rejected dead and out-of-range targets, and resurrection consent. High-level Cleric skills 10273 and 10274 are learnable again. The internal status 10272 no longer occupies their skill-book cell. Special resurrection keeps its linked status through the offer and applies it only when an accepted revival resets the character. The packed statuses checked for 10267, 10273 and 10274 last 120 seconds. Individual special stat formulas and simultaneous two-client behavior still need verification.

## Effects of skills in combat

These effects were missing or wrong until December 25, 2026. "Read" means that the 1.696 client prints the number with this meaning in its skill description, or names the state in its text. "Inferred" means that the data holds the number and the meaning comes from its size and its neighbours. Numbers that exist nowhere are in `crates/silkroad-game-base/src/balance.rs`.

| Parameter | Effect on the server | Meaning of the number |
| --- | --- | --- |
| `cspd` Decay, state 17 | Lowers the physical defence by the points in the data, at most by 30% | State and stat read (007453F0, `DE_UIIT_MSG_STATE_SKILL_CURSING_CURSE_PD`). Points inferred: they grow with the grade, 17 to 942. The limit of 30% is a local decision |
| `csmd` Weaken, state 18 | The same for the magical defence | As above |
| `cssr` Impotent, state 19 | The victim deals 20 to 35% less damage, physical and magical | Stat read. Percent inferred: the number stays near 35 on every grade. Taken from the finished damage and not from the attack: a local decision |
| `csit` Division, state 20 | The victim takes 30 to 35% more damage | The texts disagree. The state text says less defence, most skill texts say more damage taken. The second is used. Percent inferred |
| `fb` Frostbite, `sl` Dull | Walking and running are 35% slower, for players and monsters. 30D0 tells everybody in sight | Slower movement is read. The 35% is a local decision, there is no number. Slower attacks are read too and still missing |
| `stri`, `inti` | A blessing adds STR or INT to fights, HP, MP and the character window | Points read. The second number is read as "maximum of target ability's %d%%". Applied to the points without equipment, which is inferred |
| `hst2` | The rogue sprint adds 48 to 180% running speed. The better of skill and speed drug counts | Read |
| `ru` | Extra reach. On an attack for that attack, on a buff for all shots with a bow or crossbow | Tenths of a metre read. The unit of the weapon range is the same, inferred |
| `setv` and `getv` | A European attack passive raises the attack of the skills that ask for its name | Percent read for E1SA, E2SA, E2AA, CBAT, DGAT (physical) and EAAT, COAT, FIAT, LIAT, DTAT, BLAT, MUAT, HLAT (magical), 01049370. The highest rank counts, inferred. How it joins the mastery is a local decision, see below |
| `da` | 1.5 times the damage against a target that lies on the ground, 1.25 times for the first Chinese family | Read as down-attack damage in percent. The client says "150% Increase", so 2.5 times is possible. Skills without a bonus carry 100, so 1.5 is used, inferred |
| `thrd`, `terd` | A curse of ten seconds on the hit rate or the parry rate of a player or a monster. The victim cannot cancel it. It ends with a free PvP fight | Points read (0104CC90, 0104CB60) |
| `dmgr` | Returns part of a direct hit to an attacker in reach. A deadly hit, a drain and returned damage are not returned | Chance, physical percent, magical percent and radius read |
| `real` | Lowers the chance of the states in its mask up to its grade | Chance, grade and mask read. The percentage is taken from the chance (80% becomes 40%), inferred. Two sources multiply |

Not built:

- `reat` lowers the strength of the first six states. What a lower strength does is unknown.
- `onff`, the MP that a song or dance costs every five seconds. The cost is read. Songs still end after 30 seconds like any other buff, so they need to become switches first.
- Attack values other than damage: hit rate (E2AH, DGHR), ranges, MP, duration and the attack that only counts while hidden (DGAA). STDU and STSP do count, see [stealth](systems/stealth.md).
- `reqc`: the client only offers some attacks against a fallen target. The server does not check it.
- `da` of the socket stones KDD, and `real` against being knocked down.

### When a curse lands

A skill without damage on an enemy runs like a support skill: B070, B071 when the preparation and cast time are over, then B074. The state, the entry as an attacker and the threat on a monster come with B071. Until December 25, 2026 the state came at once and B071 was missing, so the caster stayed in the casting pose.

The client only leaves the wait animation of a skill for B071: flag 1 plays the shot (00A29A80), flag 2 cancels (00A222A0). B074 does not end it. Read from the client. That the state lands with B071 is inferred, attacks deal their damage there too.

The server checks again at the release. B071 with flag 2 and no effect follows when the caster is dead, stunned, walking or travelling, or cancels, and when the target is dead, gone, travelling, out of reach, in town or no longer an opponent. MP and cooldown are not returned, as for support skills.

The data holds 597 skills of this kind. 287 have a cast time and 180 of those have a wait animation, all European. The 310 without a cast time have none, so B070 and B074 are enough for them. Among all other support skills without a cast time only the dashes have a wait animation, and their movement ends it.

An imbue rolls each of its states on its own chance. Ice imbue 91 freezes at 5% and gives frostbite at 25%. Only the first state was rolled before.

### Attack passives and the mastery

Every Chinese attack asks for a value MAAT that no passive sets. It is probably the mastery bonus. European skills ask for their own names instead, so in the original the passive may replace the mastery bonus. This server gives the mastery percentage to everybody. Half of the passive is added to it (`PASSIVE_ATTACK_SHARE`, a local decision), so nobody becomes weaker: at level 120 the factor goes from 2.2 to 2.8.

### Numbers before and after

Average of 6,000 hits with the real data, plain equipment of the level, three points a level in STR and the mastery at the level of the character. The test `skill_damage_tests` prints them.

| Case | Level 20, `MOB_CH_STRONG_CHAKJI` | Level 101, `MOB_SD_CRUELRAIDER` |
| --- | --- | --- |
| Player hits, no effect | 92 | 4,126 |
| Monster under Decay, before and after | 107, 111 | 4,537, 4,740 |
| Monster under Division, before and after | 117, 124 | 4,847, 5,564 |
| Weapon swing with the passive of the level, before and after | 92, 106 | 4,134, 5,676 |
| Down-attack, target standing and lying | 145, 218 | 5,177, 7,733 |
| Monster under a parry curse of 43 or 94 | 99 | 4,339 |
| Monster hits, no effect | 137 | 823 |
| Impotent monster hits | 90 | 534 |
| Player under Decay, before and after | 153, 160 | 1,100, 1,243 |
| Player under Division | 178 | 1,071 |
| Monster under a hit curse of 43 or 94 | 126 | 736 |

"Before" is the old formula with the same state on the target. The monster health in the data is 30,929 and 34,874.

## Quests

The server adds 116 one-time Egypt quests, IDs 424–539, through Apis. They cover 24 conversations, 38 package deliveries, 8 hunts and 46 collections. Of those, 74 have prerequisites. The Rust journal previews gold rewards separately from fees. Completion validates the turn-in and updates gold and inventory in the same database transaction. Tests cover duplicate attempts, stale inventory and reward limits.

The loaded world offers 454 quests across both origins, up from 338. There are 484 rules among 1,248 published records. Of the other 794 records, 18 need unavailable targets, 12 are blocked by prerequisites and 764 still need rules. Egypt collections currently use guaranteed credit on eligible kills because the files omit the official drop rates. The next story step needs the Sphinx encounter. Repeatable training needs persistent cycle and payout tracking.

See the [quest index](quest-coverage.tsv) and [quest rules](npc-quests.md) for individual records and the data checks.

## Verification on the local installation

- The standard Rust client and NVIDIA play build compiled. The NVIDIA launch copies have identical hashes.
- 172 offline client tests and two live session tests passed. After the server restart, the Rust session read a four-character roster. SilkyTest confirmed NPC dialogue and five supplier choices without claiming an item, rejection of unsolicited rewards, the consignment query, sitting and standing.
- 138 agent, protocol and persistence tests passed. Nine additional packed-data and database tests and three isolated quest integration tests also passed. The Egypt generator matched all 116 checked-in records. The restarted agent reported 454 normal, zero daily and zero event quests available.
- The live tests used the Rust network session. They did not open the graphical game, spend an item, play audio through speakers, or run a two-player official/Rust party. For a manual comparison, check a speed drug from both viewpoints, interrupt a prepared heal, step outside the group radius during wind-up, then decline and accept separate resurrection offers. Confirm that only the accepted special resurrection produces a two-minute status and that teleporting preserves the time left.
