# What a death costs

A death by a monster takes experience. The number of 2 percent is the owner's decision, the rest follows the client.

## Rules

- The loss is 2 percent of what the whole level needs, but at most what the player has in this level. The level, skill points and skill experience are never lost.
- It starts at level 5 (`SRO_MSGTIP_54`, "Experience will be decreased when you die from level 5 onwards.").
- Every monster counts: normal ones, champions, uniques and the ones in dungeons. So does damage over time that a monster left behind.
- A death by another player costs nothing. There is no murderer status on this server, because players only fight when both agreed to it. If one is ever added, a death with that status should cost experience as well.
- Nothing is lost, whoever killed, in a battle or survival arena, in capture the flag once it exists, and for those who take part in a fortress war.
- A cape for free PvP, a job outfit and a guild war do not protect from monsters. Their fights between players cost nothing. If nobody can be named for a death, for example poison of a player who left, it costs nothing there either.

`death-experience-loss` under `[game]` changes the percentage. 0 turns the loss off.

## Getting it back

A resurrection returns a part of what the last death took.

| Way | Part | Source |
| --- | --- | --- |
| Force and Cleric resurrection skills | 1 to 36 percent, by skill level | second number of the `resu` parameter |
| Resurrection scrolls | 0, 60 or 100 percent | third parameter of the item |
| Return point, free revival of beginners | nothing | |

The amount is kept in memory. Signing out while dead forgets it.

## Packets

| ID | Direction | Layout | Evidence | Client address |
| --- | --- | --- | --- | --- |
| `3056` | update | u32 source, i64 experience, i64 skill experience, u8 flags and more | Read | `00DDB810` |

- A negative experience takes the branch at `00DDBCD4`. The client lowers the bar and prints `UIIT_MSG_STATE_LOSE_EXP`, "[%I64d] experience points lost."
- If the experience falls below zero, the client itself goes down a level, with assertions that the level was above 5. The server never sends that much.
- What a resurrection returns comes with the character data after the reset, without a message.
- The Rust client reads the field as unsigned. It has to treat it as signed to show a loss.

## Test with the official client

1. Reach level 5 or more with some experience in the level. Note the percentage and let a monster kill you. The chat names the loss and the bar goes down by 2 percent.
2. Do the same with less than 2 percent. The bar stops at 0 and the level stays.
3. Die at level 4. Nothing is lost.
4. Turn free PvP on, wait for the cape, and let a monster kill you. The loss is the same. Repeat with a job outfit.
5. Let a second player with a cape kill you. Nothing is lost.
6. Die and let a Force or Cleric character resurrect you, then use a scroll of 60 percent after another death. The bar shows the returned part on arrival.
7. Sign out and in. The experience is the same.
