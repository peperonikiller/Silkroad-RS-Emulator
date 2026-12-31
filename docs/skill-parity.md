# Skills, party support and Egypt quests

Local client and server, December 22, 2026. This report covers the 1.696 data installed here. The F10 mall is still reserved for a later pass.

## When a monster moves during an attack

On the local 1.706 client, the English text for `UIIT_SKILL_USE_FAIL_WRONGDISTANCE` is “Cannot use the skill on this target.” The server previously sent this error when a monster walked beyond release range during preparation.

The agent checks reach before the draw. If a previous swing delays the start, the player closes the gap before using the requested skill. Once `0xB070` starts a prepared attack, a monster walking out of weapon range can still be hit by the original `0xB071` release. The monster must remain in view, outside town, on the same map instance and reachable past dungeon walls. The usual death, eligibility, equipment and cost checks still apply. Only a successful release spends resources and starts cooldown.

Only a skill with a preparation time is prepared: `0xB070` first, the hit with `0xB071`. An attack with only a cast time swings at once in the client, and `0xB070` brings its hit. In the client data, all 1,006 player attacks without a preparation time have no waiting pose in `skillaniset.txt`, and all 1,062 with one have a pose to draw. `0xB071` plays the shot only for a skill that waits (00A29A80). Until December 30, 2026 the server also held back the hits of the first group. The client then showed the number about two seconds after the start, and not at all when the next blow came first. The health bar of the monster stayed full. This concerned the normal attacks of the cleric rod, both staffs and the crossbow, and most sword and glaive skills. 56 ranks of two European skills (`CLERIC_BATTLEA_CROSS_B`, `WIZARD_FIREA_POINT_A`) are drawn without a waiting pose. They still get their hit with `0xB071`, which nobody has watched yet.

To check a prepared attack, use a bow skill with a draw (`SKILL_CH_BOW_CRITICAL_A`) on a retreating monster near maximum range. Give the command once. Expect one wind-up, one release with the same instance number and one MP debit. The agent logs the distance when the monster has moved past the release limit. Repeat while changing targets during the first wind-up.

## Chinese Recovery tab

The Chinese character spawn list must include mastery `276` without a secondary ID. The official 1.706 data places it in `UIIT_CTL_CURE_SKILL` (Recovery) and calls the skill tree inside it Force. The three elemental trees use `277` and remain separate. A missing reference such as `267` is skipped at login, so the client will not show the tab even for a trained character.

With the updated agent, log in on a Chinese character, press S and open Recovery between Force and Job. Check that Force Mastery starts at level zero. Raise it, log out, and check the saved level after signing in again. Installations that override `game.masteries.chinese` should also replace `267` with `276` in their override and restart the agent. No database migration is needed.

To check learning and effects, set `SILKROAD_MEDIA_PK2` to the local official archive and run `cargo test --locked -p silkroad-agent --bin silkroad-agent packed_recovery_ranks_and_effects -- --ignored`. The test sends each eligible rank through the learning handler and checks the main effect of each skill at its highest rank through level 110.

## Player debuff timers in 1.696

The owner's `0x30D2` table comes before the public `0x3057` status mask. Each set bit in ascending order has a 32-bit total duration, 16-bit elapsed time and 16-bit effect value. The client multiplies both times by 100 ms at `00DDC89B` and `00DDC8A6`. The icon stores them at offsets 8 and 24, advances the second and subtracts it from the first (`00B83C48`, `00B871C9`). A six-second burn after 100 ms therefore sends 60 and 1. Reapplying the same effect starts a new timer even when the mask stays the same.

To verify, take a timed hit and watch the icon. Get hit again with the same effect before expiry. Check the timer restarts, a different effect keeps its own time and curing clears the icon. A nearby observer should see the status without receiving the owner's timing table.

## Knock-down

The hit list of `B070` and `B071` carries a place after a knock-down (value 4) as well as after a push (value 5): region and three i32 (client `01052890`, jump table `01052B08`). `00A21D25` slides the victim there before it falls. The server sends the place where the victim already is, so nobody moves. Without it the client takes the following bytes as the destination, and the victim slides away for minutes on every screen. A deadly hit (`80`) has no place.

## Players receiving knockback

A surviving player struck by a direct knockback moves away from the attacker by the distance in the skill data. The server checks the path, closed regions, town boundaries and the transport leash. Blocked or fully absorbed hits, knockdown and lethal hits do not push. Each damage event displaces a given player at most once. Linked stages can push separately. For example, the installed 1.706 data gives each of the three stages of rank-one 5 Arrow Combo (19345, 20472, 24919) a 2 m push.

The victim and observers get the validated landing in the 0x05 hit result of B070 or B071. The damage value is followed by a region and three signed 32-bit offsets. Sending a separate B021 stop or B023 correction can place the victim at the destination before the impact animation. The server preserves facing and discards movement input during the two-second recovery. Skills remain available.

Use opposing Free PvP teams on open ground. Compare both views after a successful Shield Trash (7384, 8 m) or Ghost Spear - Prince (54, 5 m), click again after recovery and check the saved position on reconnect. Also check the charge path (18601) and a monster using skill 821.

## Power Shot and monster pushback

Power Shot (8073 at rank one) has `kb 50 50` and `da 150` in the local 1.696 pack. It rolls a 50% chance to push the target five metres and deals extra damage to a fallen target. Blast Shot (8170) has `ko` instead. It can knock a target down. Intense Shot and Triple Shooter have pushback on their later stages. The agent uses the existing per-hit rolls for all these skills.

Retain the existing checked endpoint and a single B023 correction. The [SRO Codex combat reference](https://srocodex.com/mechanics/combat) documents a two-second walk restriction after knockback with skills still available. This is a recovery window, not a movement velocity. Skip queued movement until recovery ends. Do not inject a temporary run speed or walk animation. Original visual timing still needs a native capture.

With 1.696, equip a crossbow and bolts and use Power Shot repeatedly on a surviving monster in open ground. Watch from a second character. On a successful roll both should see one displacement away from the shooter and a two-second pause before pursuit. Repeat beside a wall and verify the monster stays on the walkable side. Run `power_shot_and_upgrades_push_only_on_the_configured_stages` with `SILKROAD_MEDIA_PK2` and `--ignored` for packed data and two simulated viewers.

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
| `fb` Frostbite, `sl` Dull | Walking, running and attacking are 35% slower, for players and monsters. 30D0 tells everybody in sight. An attack takes as much longer until the next one | Slower movement and attacks are read. The 35% is a local decision, there is no number |
| `es` Shock, state 2 | Half of the parry rate. The chance is the one in the data | "Your parry rate will be reduced" read. All ranks hold 50 as the third number, percent inferred |
| `dn` Darkness, state 13 | 30% less hit rate, also for monsters | Lower hit rate read. Percent inferred, the number is 30 on every rank |
| `bl` Bleeding, state 11 | On top of the damage 10 to 20% less physical and magical defence | Read as "as well as your physical/magical defense power". Percent inferred: the number does not grow with the grade |
| `ds` Disease, state 15 | Every other state has a 20% (from monsters 40%) higher chance, so 50% becomes 60% | "The chance of getting a bad status increases" read. That it multiplies the chance is inferred |
| `my` Short sight, state 10 | A shot, a spell or a curse reaches 5 to 6.2 metres less. Nobody falls below 6 metres, so a blade loses nothing | "The range of long distance attacks will be reduced" read. The unit is taken from `ru`, inferred. The limit is a local decision |
| `cshp` Panic, state 21 | Skills give half of their HP | "Only receive part of it" read. The part is the fifth number, 50 on every rank, inferred. The state also delays potions and stops the natural recovery of MP. It took 10% of the attack before, which no text says |
| `fe` Fear, state 9 | A player can neither select nor attack nor curse whoever caused it. A monster stands still in front of that player | "You cannot select or attack the target you fear" read. An attack that already began lands, and area damage is not affected: local decisions |
| `rt` Bind, state 7 | A magical hit ends it, a physical one does not | "A magical attack will release you" read |
| `reat`, `bgra` | The states in the mask arrive with 18 to 272 points less strength, but never with less than 1 | "Effect reduced" read. Strength is the scale that cures are measured by, so a weaker pill ends the state. That chance and damage stay the same is a local decision, because no number says otherwise |
| `apau` | Points on top of the physical or magical attack, 6 to 475 and 44 to 1,077 for the ranks up to level 110. They were added as percent before, which multiplied the damage of these stances | "Increase %d Phy./Mag. atk. pwr." read. They come after the mastery, inferred |
| `spda` | The shield loses 17 to 90% of its physical defence, and the attack gains 27 to 145 points | "Reduce %d%% Phy. def. pwr. of shield, Increase %d Phy. atk. pwr." read |
| `stri`, `inti` | A blessing adds STR or INT to fights, HP, MP and the character window | Points read. The second number is read as "maximum of target ability's %d%%". Applied to the points without equipment, which is inferred |
| `hst2` | The rogue sprint adds 48 to 180% running speed. The better of skill and speed drug counts | Read |
| `ru` | Extra reach. On an attack for that attack, on a buff for all shots with a bow or crossbow | Tenths of a metre read. The unit of the weapon range is the same, inferred |
| `setv` and `getv` | A European attack passive raises the attack of the skills that ask for its name | Percent read for E1SA, E2SA, E2AA, CBAT, DGAT (physical) and EAAT, COAT, FIAT, LIAT, DTAT, BLAT, MUAT, HLAT (magical), 01049370. The highest rank counts, inferred. How it joins the mastery is a local decision, see below |
| `da` | 1.5 times the damage against a target that lies on the ground, 1.25 times for the first Chinese family | Read as down-attack damage in percent. The client says "150% Increase", so 2.5 times is possible. Skills without a bonus carry 100, so 1.5 is used, inferred |
| `thrd`, `terd` | A curse of ten seconds on the hit rate or the parry rate of a player or a monster. The victim cannot cancel it. It ends with a free PvP fight | Points read (0104CC90, 0104CB60) |
| `dmgr` | Returns part of a direct hit to an attacker in reach. A deadly hit, a drain and returned damage are not returned | Chance, physical percent, magical percent and radius read |
| `atca` | More damage against a target in one of the states of the mask: 50% for the warrior against sleep, bind, dull and stun, 20% for the warlock against the four curses. Several states do not add up | Mask read from the state bits, percent inferred from the texts of the skills |
| `hwir` | No change to the existing Berserk rolls | The client describes increased gain for Dark Mentalist skills. It does not tell us whether this changes the amount or the probability. Awaiting server evidence. |
| `real` | Lowers the chance of the states in its mask up to its grade | Chance, grade and mask read. The percentage is taken from the chance (80% becomes 40%), inferred. Two sources multiply |

`reqc` bit 1: the down attacks of the Chinese sword need a target on the ground (170 levels in the data). The client offers them only then, and the server checks it when the attack begins. If the target got up meanwhile, the attack is refused and the player goes on with ordinary blows (local choice). A blow that has begun lands.

Not built:

- `hwir`: the passive of the warlock with more Berserk (200 to 275%) and the VIP buff 37576. The existing odds stay, see the table.
- Combustion wastes MP according to the text ("MP will be wasted for a fixed time"), and Panic takes HP. No number names an amount.
- Kinds 5 to 7 of `msch` and the skills of a monster for a transformed player. Everything else about `hntp`, `msch` and `mcap` is in [transformations](systems/transformations.md).
- `da` of the socket stones KDD, and `real` against being knocked down.

### All effect codes of the player skills

Counted over the 6,284 ranks of Chinese and European skills up to mastery level 110. The server reads the operands of all of them; no rank has a part that it cannot parse. **Works** means that the effect is applied and has a test. **Partly** and **open** name what is missing. **Marker** means that the client prints nothing for the code and no effect is known.

| Codes | State |
| --- | --- |
| `att` `mc` `pdmg` `dmgt` `cr` `kb` `ko` `da` `atca` `cnsm` `ru` `efr` | Works. Damage, number of hits, fixed damage, damage as MP, critical hits, push, fall, down attack, against states, ammunition, range, area. `da` on socket stones is open |
| `reqi` `reqn` `reqc` | Works. Weapon, armour of a passive, target on the ground, music |
| `getv` `setv` | Works, except `BDMD` for Temptation and `MAAT`, which no passive sets. See the trained values |
| `dura` `puls` `onff` `nbuf` `bbuf` | Works for the first three. The last two are markers |
| `heal` `mwhh` `mwmh` `rhru` `eshp` `resu` `rmut` `irgc` | Works. Heals, resurrection, natural recovery |
| `defp` `dru` `apau` `spda` `hr` `er` `br` `hpi` `mpi` `stri` `inti` `hste` `hst2` `dcri` | Works. `apau` and `spda` since December 27, 2026 |
| `pmdg` `pmdp` `pmhp` `chcr` `cmcr` | Works. What a stance or a resurrection costs |
| `dgmp` `odar` `pw` `dmgr` `dcmp` | Works. Absorption, walls, returned damage, less MP |
| `fz` `fb` `es` `bu` `ps` `st` `se` `rt` `sl` `bl` `dn` `ds` `my` `fe` | Works. The states of the first and second kind. `es` `rt` `bl` `dn` `ds` `my` `fe` showed an icon and did little or nothing before |
| `cspd` `csmd` `cssr` `csit` `terd` `thrd` | Works. Curses |
| `cshp` `csmp` | Partly. Half of the heal, slower potions and no natural MP. The lost HP and MP have no number. The last three numbers of `csmp`, 50 50 5, are unknown |
| `real` `reat` `bgra` `curl` `curt` `rcur` | Works. Resistance, weaker states and cures. How a weaker state differs apart from its cure is not known |
| `tnt2` `pwtt` `tant` `dtnt` `mwdt` `pola` | Works. Hostility |
| `lnks` `lkdd` `lkdr` `lkag` `lkdh` `abnb` | Works. Links. The third number of `lnks` (2 to 4) is not used for the party links and for the damage over time of the warlock, because its meaning there is unknown |
| `lks2` | Marker, only next to `lnks` of the warlock and of Mana Switch |
| `ca` `hitm` `tel3` `tele` `tel2` `tb` `trap` `summ` `lfst` `mwhs` | Works. Temptation, Scorn, Charge, dashes, Bloody Trap, fire trap, hawk, drain |
| `hide` `dtt` `dttp` `hntp` `msch` `mcap` | Works for the kinds that players have. See [stealth](systems/stealth.md) and [transformations](systems/transformations.md) |
| `ovl2` `ycdc` `rpcs` `repl` `skc` `efta` | Works. The rules of songs and dances, and what a hit ends |
| `hwir` | Open, by decision. More Berserk of the Dark Mentalist |
| `psog` `scls` | Marker |

Zombie (`zb`) and petrify (`stns`) come only from monsters. The [checks with two connections](#checks-between-two-connections) cover the skills that had not been tried between players.

### Checks between two connections

`game/two_player_skill_tests.rs` sends the request of one client through whole frames of the server and reads what every client gets. It uses the real skills: heal and group heal, resurrection up to its level, the hawk, the damage over time of the warlock, the taunt, Charge, Scorn, Temptation, the down attack, fear, a state and a buff for somebody who arrives later, a hiding stone and a detection mark. `flat_buffs_pass_a_loading_screen_and_end_with_the_session` covers a gate and signing out. Flat buffs end when a character signs out, as before. None of this replaces a look at the official client.

### The buff after a special resurrection

The skill names it in `rmut`. Whoever accepts the offer has it for 120 seconds.

| Parameter | Effect on the server | Meaning of the number |
| --- | --- | --- |
| `hpi` | 45 to 75% more HP | Read |
| `odar` | 45 to 75% less damage taken, physical and magical | Read |
| `pmdg` | Half of the own damage, physical and magical | "Decrease ... %d%%" read |
| `chcr`, `cmcr` | At the end 20 to 50% of the HP and MP left are gone. It never kills | Read |

- The price is due when the time runs out and also when the player ends the buff with a click. The click is a local decision, because the icon would be a way around it. Death ends the buff without a price.
- It passes a gate with the time left, and it stays with a character who signs out. The time runs on meanwhile. If it ran out, it ends one second after the return, with its price. Local decision, for the same reason. The agent keeps this in memory, so a restart of the agent forgets it. Other skill buffs still end when a character signs out.

### Hostility and heals

Until December 26, 2026 these numbers did nothing, or almost nothing. The words in quotes are what the client prints.

| Parameter | Effect on the server | Meaning of the number |
| --- | --- | --- |
| `mwhh`, `mwmh` | A heal gives 105 to 300% of the magical attack of the caster's weapon on top of its own HP, 90 or 150% on top of its MP. The same for every step of a heal over time | "Weapon Magical Attack %d%%" read (01043F70 to 010443B0). The middle between the lowest and highest attack of the weapon, with its plus and quality but without INT and mastery, is inferred. A broken weapon gives nothing |
| `tnt2` | First number: hostility points on top of the damage. Second: percent more hostility from the damage. On a buff (Vital Increase, 300%) for everything the warrior does | "Taunt %d" and "Increase %d%% Aggro" read (0103696F). One point is worth one damage, inferred |
| `pwtt` | Provoke and Howling Shout add 2000% of the physical attack of the weapon as points | "Weapon Physical Attack %d%%" read |
| `tant` | Hostility points of a skill without damage | Inferred from its name and size. The client prints nothing |
| `dtnt`, `mwdt` | Takes points, and a share of the magical attack of the weapon, from whoever the monster is after. It changes its target if somebody else is hated more. If nobody is left it lets go and walks home | "Decrease %d Aggro" read. That it concerns the current target follows from the description of the skill |
| `pola` | Noise and Water Harmony: monsters up to the level do not start a fight. Whoever attacks them is still attacked | "Preemptive attack prevention (Level %d)" read. The first number, 1 or 3, is unknown. That uniques are not impressed is a local decision |
| `dcri` | Critical Void lowers the critical chance of an attacker by 14 to 50% | "Increase ER Critical" read. Percent as for the option of the equipment, inferred |
| `pmhp`, `pmdp`, `pmdg` | The price of a stance: half of the most HP (Life Control, Crossbow Extreme), 40 or 70% of the defence (Crossbow Extreme, Desperate Dagger, a Warlock buff), 35% of the damage (Vital Increase) | "Decrease ... %d%%" read |

Skills that need no target and strike everything around the caster did nothing to enemies. They put a buff without effect on the own party. The last number of `efr` says whom an area reaches: 8 players, 16 monsters, 24 both. It concerns Howling Shout, the Warlock's Mirage, the poison cloud of the rogue, the higher ranks of Lightning Shock and the Chinese ice field. A curse on one enemy now also spreads to the others in its area. Players are only reached under the free PvP rule and never in the own party.

### Trained values

A European passive sets a value under a name (`setv`), and a skill asks for it (`getv`). The meaning of each name is read from the tooltip code of the client (01049000 to 0104B800). How the server uses it, `game/training.rs`:

| Name | Effect |
| --- | --- |
| HLRU | Heals of the cleric give this percentage more, with the share of the weapon |
| HLMD, WIMD, RIMD | The skill costs this percentage less MP |
| HLFS, HLMI, HLBP, HLSM | Blessings of this cleric give more STR, INT, physical or magical defence |
| WIRU, CBRA | More range |
| E2AH, DGHR | Points of hit rate for the skill |
| DGAA | More physical attack for the first dagger strike out of stealth. The client says "only effective under stealth status". The strike ends stealth, so the server remembers it for that one attack, inferred |
| RPDU, RPTU, RPBU | Poison of the rogue: more damage, more strength, a longer time on the blade |
| DTDR | Damage over time of the warlock lasts this percentage longer |
| BSHP | The drain gives this many HP more |
| SAAA | More damage at every step of the warlock's aura |
| TRAA | More damage of the Bloody Trap |

Recovery Division (`eshp` with an interval) stays with its cleric. Every five seconds it heals the member in reach who has the smallest share of HP left. Before, it chose one member at the start.

### Bloody Trap, mask of horror and Mana Dry

- `tb` is the Bloody Trap: a mask, a chance, a level and the damage. The client calls the state TIME_BOMB. Its bit is 24 (00B7EC21), the bit that Innocent and the Purification Pill already named. The client knows no state for bit 23. The server used bit 24 for a fall, so everybody who was knocked down had the icon of the trap. The fall is now a mark of the server and is not sent.
- The trap explodes on its bearer after 5, 10 or 15 seconds. The mask 84545280 holds these three numbers as bytes; that they are seconds, and that chance picks one, is a guess. The stronger ranks plant a trap on each of up to three enemies. A cure removes it, and nothing happens when the warlock is gone. A player loses at most 30% of the full HP, a local decision, because the numbers are made for monsters.
- `abnb` with `st` is the mask of horror (Scream Mask), a link to one member of the party. Whoever hits the bearer from at most 15 metres is stunned with the chance in the data. "Enemies who are weak lose consciousness" is the text of the client. The server has no other test for weakness than the resistance of the attacker.
- `csmp` is Mana Dry: the state Combustion, which makes the next MP potion wait four seconds longer. Read from the text. It lasts the 30 seconds in the data. The last three numbers, 50 50 5, are unknown.
- `chcr` and `cmcr`: this percentage of the HP and MP left is gone when the buff runs out. "Buff end" is read, that it counts from what is left is inferred.

### Traps and fields

- The client draws them as objects of their own (`CISkillObj`). Where a spawn has the reference number it reads FFFFFFFF (00DDD15C), then a kind (00DDD185), the skill (00D5A600), the runtime ID and the place (00D363A0). The single spawn packet `3015` has one more byte (00D5A970), the group packet `3019` has not. The server only uses the group packet. All of this is read, and not yet seen in the game.
- `efr` with origin 3 is a circle around the object. The fire trap (`trap`) goes off when an enemy comes within 5 metres and burns up to five enemies within 7 metres. The nearest takes the full damage and the others 35% less. It is as strong as the wizard is at that moment.
- The trap lies for 120 seconds. It is gone when the wizard is more than 30 metres away (`lnks`, "beyond a certain distance" in the text), dead, or no longer there.
- `hide 4 1` hides it. The party of the wizard and whoever detects traps (`dtt` with bit 4) see it. Everybody else does not.
- The poison field poisons up to five enemies in 10 or 12 metres every three seconds, with the chance in the data. Nothing in the data hides it. It lies for the 30 seconds in the data.
- A character has one trap and one field. A new one replaces the old one, because the last numbers of `lnks` are 1 on every rank. Inferred.
- Both hurt monsters, and players only where a free PvP fight allows it. Nothing happens in towns. The number over the head comes with `B0BC`, see below.

### Numbers without a swing

`B0BC` shows damage that no attack animation carries (`00DCE390`). The first byte is a kind:

| Kind | Fields | What the client does |
| --- | --- | --- |
| 1 | u32 that is never used, u8 flags, u32 target, u8 count, 3 bytes for each hit | Shows each number |
| 2 | u32 object, u32 skill | Plays the effect of the skill |
| 3 | u32 object | Plays the end of its current skill |
| 4 | u8 flags, u32 target, u16 damage | Shows the number and `SKILL_EU_WARLOCK_BLOODA_EXPLOSION_A` |
| 7 | u32 object, two places (u16 region, three i32), u32 milliseconds | Moves the object and turns the camera |

Bit `80` of the flags also plays the death. The server leaves it at 0, because a death has its own message. It sends kind 4 when a Bloody Trap goes off, and kind 1 for traps, areas, the hawk, returned damage and towers of a fortress. That the original used kind 1 for all of these is inferred. Burning, poison and bleeding still show no number: nothing says whether they did. Not seen in the game yet.

### Charge, Scorn and Temptation

- Charge (`tel3`) hits and moves the warrior next to the target. The client reads the kind of a result as flags: 1 is damage and 8 is a place (00A211A0). Charge sends both. The warrior stops two metres before the target, a local decision, and stays in place when the way is blocked.
- Scorn (`hitm`) is a curse. Whoever has it attacks only the rogue, until it runs out, the two are too far apart or they may no longer fight. The text names the effect. How the original carries it out is inferred.
- Temptation (`ca`) makes an ordinary monster attack the monsters around it for the 30 seconds in the data. Champions, giants and uniques are immune. The text names the effect. The choice of the target is a local decision. The number `BDMD` is unused.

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

## Party skills

Songs, dances, links and walls took MP, showed an icon and did nothing until December 25, 2026. "Read" and "inferred" mean the same as above, "local" is a decision of this server.

### Songs, dances and other skills that stay on (`onff`)

| Rule | Source |
| --- | --- |
| The skill stays on. Every 5 seconds it costs MP: the start price for songs and dances, a quarter of it for walls, less for Awesome World | Read |
| Without enough MP for the next round it ends | Inferred |
| A right click on the icon ends it (7074, action 5). A second use is refused with "overlap" (0x0C) | Read (00B827A0, 00B80460) |
| Party members within 70 m get the effect, at most 8 with the bard. Passives and Awesome World add to the 70 m | Read (`efr`, MUER, DSER) |
| Walking out of reach ends it for that member, coming back returns it. Reach is measured once a second, leaving the party or the map counts at once | Local |
| Two bards: effects with the same `ovl2` number do not add up. The stronger one counts, and the bard keeps the own one | That they do not add up is inferred, the rest is local |
| A member cannot switch off the song of somebody else | Local |
| Own music blocks other own music, not the music of others. A dance is blocked by every dance, also of others, and by own music | Read (00B80460) |
| A dance needs the music of another player in reach (error 0x32). Awesome World needs own music (0x57) and lets its bard dance to it | Read (`reqc`, 00CDD5A0) |
| A dance under Awesome World has half the effect: the server starts the `_DD` rank. The icon then shows that rank | The ranks and their link (`rpcs`) are read, that B0BD names the `_DD` rank is inferred |
| An own attack ends songs and dances. Another skill ends a dance | Read. That moving does not end them is inferred, because no text names it |
| A hit that costs health ends them with a chance of 80% less the passive (Prism for songs, Screen Dance for dances) | "With a probability" is in the Korean text. 80 is the third number of `skc`, inferred. So is the subtraction |
| Another weapon, a broken instrument, death, a gate and signing out end them | The instrument is read (`reqi`), the rest is local |

Effects: `odar` absorbs physical (mask 4) or magical (8) damage, `hr` hit rate, `dru` damage, `rhru` more HP from skills that heal, `dcmp` less MP for every skill. BDMD makes bard skills cheaper. All read. Several absorptions multiply, a local decision.

`odar` was treated as Snow Shield (`dgmp`) before. Every song, scroll or guard with it took MP from its bearer. Now only Snow Shield does.

**B0BD and the buff list of a spawn** carry one more byte for the 139 skills with `efta`: all songs and dances and the group recovery of the cleric. 1 is the own skill, everything else is not. The client draws the music around the player with 1 and the effect of a listener around everybody else (00A20A29). Both packets work alike, only the opening effect is missing for who arrives later (009DCC4D). Without it the client read the timer mode as that byte and the first byte of the time left as the timer mode (00DCDA90, 009DF1F0). A skill that stays on has timer mode 1 and no time.

B0BD has two more optional fields between that byte and the timer mode (00DCDA90). The list of a spawn has neither.

- **Added time**, u32, for the 226 skills that ask for RPBU, STDU or DTDR: the milliseconds that a passive of the caster adds to the time in the data. The time left contains them. The icon subtracts one from the other (00B83320).
- **Scorner**, u32, for the eight ranks of Scorn (`hitm`, 7921 to 7928): the unique ID of the rogue. The victim's client drops another target, turns the view to the rogue and prints who cast the skill. If it does not know the rogue it closes. That happened with every Scorn while the field was missing, because the client took the time left for the ID. So the server holds the message back until the victim sees the rogue, who may just come out of hiding, and leaves Scorn out of the list after loading.

### Links (`lnks`)

| Skill | Effect | Source |
| --- | --- | --- |
| Pain Quota and the three Chinese damage divisions (`lkdd`) | 25 to 60% of a hit on the linked member is spread evenly over the party within 150 m, the victim included | Percent, reach and "evenly" read. That the victim takes a part is inferred |
| Physical and Magical Fence (`lkdr`) | The warrior takes 18 to 60% of the physical or magical hits on the linked member | Read |
| Protect (`lkag`) | 36 to 75% of the hostility that the linked member causes goes to the warrior. Experience and loot stay | Percent read, the rest inferred |
| Mana Switch (`lkdh`) | Half of the damage that the linked player deals comes to the bard as MP, up to the limit of the rank for each attack | Read. That the limit counts for each attack is inferred |

Rules for all of them:

- The first three need a member of the party, never oneself. Mana Switch works on every other player and on monsters. Read: the text says "a target around you" and the target flags of the skill hold monsters. The bard then gains from the damage that the monster deals, until it dies or is out of reach.
- Both sides carry the buff. The link ends for both when one side dies, signs out, uses a gate, goes out of reach, leaves the party or cancels. The reach is read, the rest inferred. The client cancels a link with the token of the buff in the request (00D3D180), which the server did not understand before.
- One link of a kind on either side, by the class in column 18. The caster part is read, the target part is local. It prevents chains.
- Moved damage is taken straight from the health. It is no hit: it is not moved again, not returned, not absorbed and ends no song. It never takes the last point of health. What a carrier cannot take stays with the victim. Local.
- No damage goes to a player whom the attacker may not harm. It stays with the victim. Local.

### Ice and fire walls (`pw`)

| Rule | Source |
| --- | --- |
| The ice wall holds physical hits, the fire wall magical hits | Read |
| Only for the caster | Read: no area and no target, "around oneself" |
| It has its own health, 824 to 42,885 and 1,159 to 31,701 | Read |
| It takes the whole hit until its health is gone. The rest of the last hit comes through | Inferred |
| Its absorption, 11 to 123, lowers what a hit costs it. 100 points halve the loss (`wall_loss`) | The number is read, the formula is local |
| One wall at a time. It costs a quarter of its price every 5 seconds and ends like every skill that stays on | Read |

Order for each hit: wall, absorption, links, Snow Shield, health. Returned damage counts what gets past the wall and the absorption. Damage over time passes all of them, as before.

### Live check with the official client

Two characters, a bard with a harp and a second one, in a party. A third one outside the party watches.

1. Start Guard Tambour. Both members show the icon without a countdown, the third sees the effect. MP goes down every five seconds. After a minute it is still on.
2. The second one walks 80 m away and comes back: the icon goes and returns.
3. Start the song again: "overlap" message. Right click on the icon ends it for both.
4. Dance without music: refused. Dance while the other one plays: works. Stop the music: the dance ends.
5. Own song, Awesome World, then a dance. Check that the icon of the dance appears and can be cancelled.
6. Hit a monster while playing: the song ends.
7. Warrior: Physical Fence on the second character, let a monster hit it. Both lose health. Cancel the link from each side once.
8. Ice wall, then let a physical monster hit. No health is lost until the wall breaks.
9. The third character comes into sight while the song runs, once by walking and once by signing in. It sees the music around the bard, and nobody disconnects.

## Quests

The server adds 116 one-time Egypt quests, IDs 424–539, through Apis. They cover 24 conversations, 38 package deliveries, 8 hunts and 46 collections. Of those, 74 have prerequisites. The Rust journal previews gold rewards separately from fees. Completion validates the turn-in and updates gold and inventory in the same database transaction. Tests cover duplicate attempts, stale inventory and reward limits.

The loaded world offers 454 quests across both origins, up from 338. There are 484 rules among 1,248 published records. Of the other 794 records, 18 need unavailable targets, 12 are blocked by prerequisites and 764 still need rules. Egypt collections currently use guaranteed credit on eligible kills because the files omit the official drop rates. The next story step needs the Sphinx encounter. Repeatable training needs persistent cycle and payout tracking.

See the [quest index](quest-coverage.tsv) and [quest rules](npc-quests.md) for individual records and the data checks.

## Verification on the local installation

- The standard Rust client and NVIDIA play build compiled. The NVIDIA launch copies have identical hashes.
- 172 offline client tests and two live session tests passed. After the server restart, the Rust session read a four-character roster. SilkyTest confirmed NPC dialogue and five supplier choices without claiming an item, rejection of unsolicited rewards, the consignment query, sitting and standing.
- 138 agent, protocol and persistence tests passed. Nine additional packed-data and database tests and three isolated quest integration tests also passed. The Egypt generator matched all 116 checked-in records. The restarted agent reported 454 normal, zero daily and zero event quests available.
- The live tests used the Rust network session. They did not open the graphical game, spend an item, play audio through speakers, or run a two-player official/Rust party. For a manual comparison, check a speed drug from both viewpoints, interrupt a prepared heal, step outside the group radius during wind-up, then decline and accept separate resurrection offers. Confirm that only the accepted special resurrection produces a two-minute status and that teleporting preserves the time left.
