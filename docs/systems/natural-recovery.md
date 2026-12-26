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
- Gains stop at each maximum. The ordinary `3057` update reaches the owner and nearby observers. The party UI follows normal member updates. This feature does not change potions, pets or mercenaries.

## Official client check

Use a disposable character with both bars below full, no recovery buffs and no automatic potions. Record both maxima. Stand still, then sit with the Action menu or N. Check consecutive gains before and after sitting, then stand again and reconnect. Compare the saved logout values with the next login. Confirm that full bars stay full. For a separate two-player check, watch from a nearby party member. Run `cargo test --locked -p silkroad-agent --bin silkroad-agent natural_recovery` for the timer, caps, status restrictions, movement, combat and observer tests.
