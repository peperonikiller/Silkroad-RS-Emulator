# Which skill a monster uses

No switch, no migration. A restart of the agent is enough.

Every monster has up to ten skills in the character data (columns 83 to 92). Until 30 December ordinary monsters only used the first one that does damage. So the second and later ones never came: poison, burning, frost, stun, long range and area attacks. Rats of the Rusty Rat event were the only exception (`RatCombo`).

## Rules

| Rule | Status |
| --- | --- |
| A monster chooses among all its skills that do damage | Read from the data. About 800 of the monsters that stand in the world have more than one |
| Column 66 of the skill data is the chance. Mostly all skills of a monster have 100, others for example 100 and 10, or 200, 50 and 25 | The numbers are read. That they are weights of one draw is concluded from them: pairs such as 60 and 40 add up to 100, others do not |
| A skill with chance 0 never comes this way | Concluded. These are the summons of bosses, which `game/unique.rs` starts by health |
| The choice is made once per blow and kept while the monster walks up, because the range depends on it | Local |
| A monster that cannot walk (rooted) chooses again when the target is out of range | Local |

## Not done

- **Skills without damage.** Many monsters also have skills that strengthen or heal themselves (type 3 in column 68). They are still not used.
- **Cooldowns.** About 25 skills of monsters have a cooldown that is clearly longer than the blow itself, up to ten seconds. The server waits for the end of the blow only.
- Pets, mercenaries, raiders and fortress guards still use their first attack.

## Tried with the official client

30 December, Camel Spiders (32777) in region 19004, level 103: the web attack and the poison appear between the bites. The player gets the icon and the text for poison. A small Universal Pill ends it ("Poisoned status has ended"), and the next poison comes again. A second player who arrives later sees the poisoned one in green, and sees the effect of the pill.
