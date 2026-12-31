# Player rewards from monster kills

The agent estimates solo rewards from Hebe kill messages. Quest progress and cumulative character EXP are excluded. The monster's base EXP comes from CharacterData. The matching entries in Monster EXP.csv give the same base values for the sampled monsters. LevelData supplies a separate reference for the player.

## Calculation

Use the recipient's level before the kill. Let `d` be the monster level minus that level, `g` the character level minus the highest mastery (treat an untrained character as mastery 1, clamp the gap to 0 through 9), and `L` the character level's `mob_exp`. A missing or zero reference uses 100 to keep the prior base conversion.

```text
pool = monster.exp × rank × contribution × party_bonus × D(d)
EXP  = max(1, floor(pool × (10 − g) / 10 × exp_rate))
SXP  = floor(pool × (10 + g) × 10 / L × skill_rate)
```

Both rates include the active seasonal multiplier. Each reward uses the unrounded pool. An on-level monster whose base is L pays 100 skill EXP at gap zero and unit rates. A wider gap trades regular EXP for skill EXP in different units. Every 400 skill EXP becomes one skill point.

Damage pooling, party eligibility, rank bonuses, the 5% contribution floor, scrolls and academy rewards still use the existing rules. Each eligible member uses their own reference and mastery before splitting the reward. A zero skill pool stays zero. Companions use the previous calculation.

## At the level cap

On this server the final level has its own EXP bar. An award that reaches the configured maximum level carries the remaining EXP into that bar. It fills to the exact LevelData requirement and stays at that level. For example, if a kill is worth 45 EXP and only 7 fit, the client gets a gain of 7. Further kills at 100% give zero character EXP. Skill EXP and its conversion to skill points continue normally.

After a [monster death](systems/death.md), the character can earn back lost EXP and fill the final bar again.

## Evidence and limits

The [server tests](../silkroad-agent/src/game/exp.rs) replay 41 observed kills at character levels 1–10, with 40 reported skill rewards. The effective session multipliers of 1.09, 1.30 and 0.545 are estimates used only by the replay. They include unknown bonuses and should not be applied on top of configured rates. The replay fits 28 EXP and 30 skill EXP values exactly. Each remaining recorded value differs by one. These are the same observations used for calibration.

The factor D is an estimate. Measurements cover normal and Champion kills, mastery gaps 0–2 and selected level differences from −9 to +8. The only −6 kill was an event Snow Slave, so its estimated 0.82 applies only to that monster at that difference. Ordinary −6 and +5 through +7 are interpolated. Outside the observed range the curve keeps the 10% minimum and 130% maximum. High-level scaling, exact intermediate rounding and unreported skill gains need more observations.

At unit rates a level 3 character with mastery 2 killing a normal level 1 Mangyang has a pool of 24 × 0.94 and a reference of 71. The result is 20 EXP and 34 skill EXP. A Champion doubles the pool before flooring, giving 40 EXP and 69 skill EXP.

Run the replay with `cargo test --locked -p silkroad-agent --bin silkroad-agent hebe_kill_rewards -- --nocapture`. The leveling simulation also uses the player calculation. The existing published kill-time table predates this change.
