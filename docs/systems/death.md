# What a death costs

A monster death costs 2% of the current level requirement by default. The rate and level loss are server settings and owner decisions. The native client handles a level loss in its signed EXP update.

## Rules

- Round the penalty down to whole EXP. At exactly the penalty, the character stays at the same level with zero EXP. Above level 5, if the bar holds less, drop one level and deduct the shortfall from the previous level's full bar. A single death cannot take more than one level.
- Level 5 is the floor. A level 5 character can lose all current EXP but stays at 5.
- Keep the highest level reached, attributes, free stat points, skill points and skill EXP. Regaining an old level pays no extra STR, INT or free points.
- It starts at level 5 (`SRO_MSGTIP_54`, "Experience will be decreased when you die from level 5 onwards.").
- Every monster counts: normal ones, champions, uniques and the ones in dungeons. So does damage over time that a monster left behind.
- A death by another player costs nothing. There is no murderer status on this server, because players only fight when both agreed to it. If one is ever added, a death with that status should cost experience as well.
- Nothing is lost, whoever killed, in a battle or survival arena, in capture the flag, and for those who take part in a fortress war.
- A cape for free PvP, a job outfit and a guild war do not protect from monsters. Their fights between players cost nothing. If nobody can be named for a death, for example poison of a player who left, it costs nothing there either.

`death-experience-loss` under `[game]` changes the percentage. 0 turns the loss off.

## Getting it back

A resurrection returns part of the actual EXP lost. If the refund fills the lower bar, the character regains the level and keeps the excess EXP. The client gets the gain as `3056`.

| Way | Part | Source |
| --- | --- | --- |
| Force and Cleric resurrection skills | 1 to 36 percent, by skill level | second number of the `resu` parameter |
| Resurrection scrolls | 0, 60 or 100 percent | third parameter of the item |
| Return point, free revival of beginners | nothing | |

The amount is kept in memory. Signing out while dead forgets it.

## Standing up on the spot

A resurrection skill, a resurrection scroll and the free revival of beginners raise the character where the body lies. There is no loading screen. Only the way back to town, and the starting places of an arena, a fortress war or the temple, load the world again with `34B5`.

1. `30BF` with 0 and 1 goes to the player and everybody nearby. For the own character the client also closes the death window (`00DDA4D6`).
2. `3057` brings the new HP and MP.
3. `3056` brings the returned experience as a gain. If it gives the lost level back, the client counts up by itself.
4. `B0BD` shows the status that the special resurrection of the Cleric leaves behind.

## Free revival at the present point

The death dialog offers **Resurrect at the present point** until the character
first reaches level 11. A character back at level 10 after reaching 11 sees
**Waiting for other player's help**. Both can still return to the specified point.

The 1.696 dialog reads the highest level at `00BB3C49` and compares it with 10
at `00BB3C51`. To check this in the official client, let a monster kill two
level 10 characters with saved highest levels of 10 and 11. Compare their
second buttons with a level 11 character's. In 1.711 only the first character
could revive on the spot. The other two could wait for help or return to town.

## Packets

| ID | Direction | Layout | Evidence | Client address |
| --- | --- | --- | --- | --- |
| `3053` | request | u8 mode, `81` for the return point or `82` for free revival on the spot | Death dialog and RebirthRequest | `00BB3C49` (eligibility) |
| `30BF` | update | u32 character, u8 0, u8 life: 1 stands up, 2 is dead | Read | `00DDA3E0` |
| `3056` | update | u32 source, i64 experience, i64 skill experience, u8 flags and more | Read | `00DDB810` |

- A negative experience takes the branch at `00DDBCD4`. The client lowers the bar and prints `UIIT_MSG_STATE_LOSE_EXP`, "[%I64d] experience points lost."
- If the experience falls below zero, the client itself goes down a level, with assertions that the level was above 5. Send the whole loss once, including any shortfall taken from the prior level.
- What a resurrection returns is a positive `3056`. The client prints the gained experience.
- The Rust client reads the field as unsigned. It has to treat it as signed to show a loss.

## Test with the official client

1. Reach level 5 or more with some experience in the level. Note the percentage and let a monster kill you. The chat names the loss and the bar goes down by 2 percent.
2. Above level 5, start one EXP below the penalty and die. Check for one level lost with one EXP left to regain it. Return to town, reconnect and earn the level again. Compare the stats with the starting values. Repeat at the exact penalty and check for zero EXP at the original level.
3. Die at level 4. Nothing is lost.
4. Turn free PvP on, wait for the cape, and let a monster kill you. The loss is the same. Repeat with a job outfit.
5. Let a second player with a cape kill you. Nothing is lost.
6. Die and let a Force or Cleric character resurrect you, then use a scroll of 60 percent after another death. You stand up on the spot without a loading screen and the bar shows the returned part.
7. Sign out and in. The experience is the same.

## Party resurrection in the official client

Two official 1.706 clients on the local server confirmed the following HP and MP values on December 28, 2026. These percentages apply to maximum HP and MP. The experience returned by the skill is a separate calculation.

| Chinese Recovery skill | Recovery | HP after acceptance | MP after acceptance |
| --- | ---: | ---: | ---: |
| Spirit Binding, rank 5 | 30% | 3/10 | 64/216 |
| Spirit Calling, rank 3 | 40% | 4/10 | 86/216 |

1. Form a party with a level 110 Chinese healer and a level 5 recipient. For this check the disposable recipient had 1 STR and 20 INT, giving 10 maximum HP and 216 maximum MP.
2. Let a monster kill the recipient. Confirm 0 HP and leave the death dialog open. Keep the healer within 25 metres so either skill is in range.
3. Select the fallen member through the party portrait and cast Spirit Binding. On the recipient's client, accept the healer's offer with **Yes**. Avoid the separate options to revive at a return point or on the spot.
4. Compare the recipient's bars with the first saved `characters.current_hp` and `characters.current_mp` after acceptance. Check immediately because regeneration changes the readings. Confirm the healer sees the member standing again.
5. After the cooldown, repeat with a second monster death and Spirit Calling. Both runs matched the first saved values in the table.
