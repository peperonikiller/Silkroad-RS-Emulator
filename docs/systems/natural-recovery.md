# Natural recovery

No switch. HP and MP come back without potions, faster while sitting.

## What the client says

| Statement | Evidence |
| --- | --- |
| "While sitting, your HP and MP increase faster." | Read, `SRO_MSGTIP_35` |
| "HP/MP recover speed increases when sitting down." | Read, `UIIT_STT_INPUT_TTDESC_24` |
| Sitting is one of two ways to replenish health, the other is recovery items | Read, `texthelp` 500 |
| Skill parameter `irgc` holds a percentage for HP and one for MP. The Harmony skills go from 20 to 390 and speak of a faster recovery | Values read. That it raises this recovery is inferred |
| Amounts, interval, a pause in a fight | Not in the client |

`3057` (`00DD4E00`) shows the new values. The server sends source `10`, the one it already uses for healing, to the player and to everybody in view. The party window follows with the next member update, at most a second later.

## Rules of the server

Every number is a **local choice** and stands in `rules` in `silkroad-agent/src/game/natural_recovery.rs`.

- Every 5 seconds a player gets 1 % of the maximum HP and MP back, 4 % while sitting, rounded up.
- `irgc` of all active buffs is added up and raises the step by that percentage.
- Dealing or taking a blow stops it for 10 seconds.
- The dead and players who are loading get nothing. At the maximum no message is sent.
- Zombie stops the recovery of HP, Combustion and Panic that of MP. This is inferred from the texts of these states.
- Pets and mercenaries do not recover. The client has no text that promises it for pets, and says that mercenaries cannot.

## Test with the official client

1. Lose HP and MP and stand still. Ten seconds after the last blow both begin to rise every 5 seconds.
2. Sit down. The steps are four times as large. Another player nearby and a party member see the bars rise.
3. Fight. Nothing comes back until 10 seconds after the last blow.
4. Start a Harmony skill with `irgc` and compare the steps.
