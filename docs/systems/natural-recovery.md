# Passive HP and MP recovery

The agent updates living, fully loaded players through the same health, mana and save paths as other healing. No configuration or client change is needed.

## What was measured

These observations come from the on-screen counters in public gameplay recordings, sampled at roughly one-second intervals. They constrain an estimate. They do not establish an exact formula or an exact match to the 1.696 server build.

| Recording and playback time | Observed values |
| --- | --- |
| [Gameplay First Look HD, 8:30–8:50](https://www.youtube.com/watch?v=uFXlvCXby2c&t=510s) | 89 to 93 of 200 HP. Increments of one around 8:32, 8:36, 8:44 and 8:48. The player attacks during the sequence. |
| [Same character at level 2, 12:03–12:33](https://www.youtube.com/watch?v=uFXlvCXby2c&t=723s) | 108 to 109 of 214 HP, then no visible increase during an extended run. |
| [MMOs.com, 6:39–6:49](https://www.youtube.com/watch?v=xnQYuL9Yr28&t=399s) and [8:02–8:18](https://www.youtube.com/watch?v=xnQYuL9Yr28&t=482s) | 131, 133 and 135 of 356 HP near combat. Later 120, 122, 124 and 126 of 356 HP with gains around 8:09, 8:13 and 8:17. |
| [Brontes wizard, 16:14–16:49](https://www.youtube.com/watch?v=DT0GIpQNiNU&t=974s) | Mana held at 7,253 of 9,586 during part of the run. Casts and fast repeated refills obscure the passive amount. Excluded from the numeric fit. |

## Server rules and uncertainty

- Every four seconds, a stationary player gains 0.5% of each maximum, rounded to the nearest point with a minimum of one. This fits all three observed HP increments. Other formulas could fit this small sample. Applying the same rate to MP is an estimate.
- The recordings have gaps between gains while moving. The agent skips moving ticks, keeps the clock running, and allows stationary combat. There is no long post-combat lockout. Death and loading reset the clock. Missed ticks never stack up.
- The 1.696 strings `SRO_MSGTIP_35` and `UIIT_STT_INPUT_TTDESC_24` indicate faster recovery while sitting. The fourfold multiplier (2% per tick) is provisional. A timed seated sample and isolated MP measurements are still needed.
- Harmony's `irgc` values are interpreted as separate percentage bonuses to each gain before rounding. Zombie blocks HP recovery. Combustion and Panic block MP recovery. These status interactions are inferred.
- The blue armour option `MATTR_REGENHPMP` adds its percentage to both gains while the piece is worn. The avatar options `MATTR_AVATAR_HPRG` and `MATTR_AVATAR_MPRG` do so for one of the two. See below.
- Gains stop at each maximum. The ordinary `3057` update reaches the owner and nearby observers. The party UI follows normal member updates. This feature does not change potions, pets or mercenaries.

## The armour option

"HP recovery/MP recovery 150% Increase" is a blue option of chest armour (`MATTR_REGENHPMP`).

**What the value means.** Settled by the client. An option is stored as its ID in the low 32 bits and one value in the high 32 bits. There are no separate parts for HP and MP. Every place where 1.696 prints this option puts that one value before a percent sign, with both names in front: `%s/%s %d%% %s` with `PARAM_HEAL_HP`, `PARAM_HEAL_MP` and `PARAM_INCREASE` (`00F69035`, `00C96404`, and the alchemy messages at `00A48A51`, `00E78FAF`, `00A442F6`, `00E634A0` and `00E74393`).

**Which values exist.** The rows in `magicoption_500.txt` and `magicoption_750.txt` only name the chest piece (`mail`):

| Degree | Values in percent |
| --- | --- |
| 1 | 90, 100, 110 |
| 2 | 90, 100, 110, 120 |
| 3 | 90 to 130 in steps of 10 |
| 4 to 11 | Five steps of 10, each degree 10 higher than the one before: 100 to 140 at degree 4, 170 to 210 at degree 11 |
| 12 to 17 | 180 to 220 |

The option comes from its magic stone or from a random roll, where it has a third of the weight of STR, INT, HP or MP.

**Inferred.** The texts do not say which recovery grows. The server raises this passive tick only, the same one that Harmony raises. Potions, healing skills and other sources stay as they are.

**Local choices.** The percentages of the option, of a second one and of Harmony are added together, and the tick rounds once: 390% and 220% give 7.1 times the plain gain. No set bonus touches recovery, so sets cannot count twice.

As with the other blue options, a piece in the bag or with no durability left gives nothing, and a value above the highest of its row is ignored. The job outfit has its own slot, so the armour under it keeps working. The option is part of the saved item and is worked out again at login. It changes the amount only: movement, death, loading, combat and the states above decide as before whether a tick gives anything.

The title bonuses with option 644 are not applied yet. They can add to `hp_recovery_pct` and `mp_recovery_pct` in `BlueBonuses`.

## The avatar options

A blacksmith can put "HP Recovery 25% Increase" (`MATTR_AVATAR_HPRG`, ID 255) on dresses and attachments, and "MP Recovery 25% Increase" (`MATTR_AVATAR_MPRG`, ID 256) on hats.

**What 25 means.** Settled by the client: percent. The tooltip of an avatar item is built in `00C66A10` with the names from `00C66E80`, here `PARAM_AVATAR_HPRG` or `PARAM_AVATAR_MPRG` and `PARAM_INCREASE`. Only options with `_STR` or `_INT` in their code, and those named `PARAM_HP` or `PARAM_MP`, are printed as points (`%s %d %s`, `00C66D54`). All others, these two included, are printed as `%s %d%% %s` (`00C66DF2`). The option table agrees: column 8 is 6 for these two and for `HR`, `ER`, `DRUA` and `DARA`, which are percentages as well, and 1 for `STR`, `INT`, `HP` and `MP`.

**Inferred.** The client says "HP Recovery" and no more. It does not say how often, or whether potions and skills count too. The server treats the options like the armour option and raises this passive tick only.

**Local choices.** The percentages of all worn pieces are added to those of the armour and of buffs, and the tick rounds once. A dress and an attachment with the option give 50%, and 260% together with armour of 210%.

The option counts from the next tick after the piece is put on, also for a player who is already hurt, and stops when it is taken off. Clothes can be changed in a fight, as before. A piece in the bag gives nothing. Avatar clothes have no durability to lose and never count as broken. A value above 25 is ignored. Worn clothes have no end date on this server. Whoever adds rented clothes has to stop their options in `equipment_bonuses` when the time is up, as the Devil's Spirit does.

## Official client check

Use a disposable character with both bars below full, no recovery buffs and no automatic potions. Record both maxima. Stand still, then sit with the Action menu or N. Check consecutive gains before and after sitting, then stand again and reconnect. Compare the saved logout values with the next login. Confirm that full bars stay full. For a separate two-player check, watch from a nearby party member. Run `cargo test --locked -p silkroad-agent --bin silkroad-agent natural_recovery` for the timer, caps, status restrictions, movement, combat and observer tests.

For the armour option, wear a chest piece with it, for example after using a matching magic stone. Compare the tooltip with the table, then compare the gains per tick with the piece on, off and broken, and again after reconnecting.

For the avatar options, have a blacksmith add HP recovery to a dress and MP recovery to a hat. The tooltips should say 25%. Sit for the comparison, because rounding can hide 25% when standing: with a maximum of 500 a tick gives 3 points either way when standing, but 13 instead of 10 when sitting. Compare the gains with the pieces on and off while hurt, and again after reconnecting.
