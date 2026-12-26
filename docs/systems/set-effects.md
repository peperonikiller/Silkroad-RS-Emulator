# Set effects

Pieces of the same set give an effect while they are worn together. There is no switch, no request and no migration. It has not been tested with the official client yet.

## What the client does (read)

- Column 62 of the item data is the set of an item. `refsetitemgroup.txt` names an option group for 2, 3, 4 and more pieces, `refmagicoptgroup.txt` has the options of a group with their values.
- The client counts the worn pieces of a set itself (`00735170`, `00735330`). Two rings count twice. It shows the sound and the shine from the equip messages (`00DD79F0`). No message about sets exists.
- It starts at the number of worn pieces, looks down and takes the first step with an effect (`010653F0`). The steps do not add up. The tooltip marks only that one step.
- "Set enforcement" (`MATTR_REINFORCE_ITEM_SET`, 389) is added to the enhancement level when the client works out the values of an item (`01060C00`). Only worn pieces of that set get it.
- "Increase all resistance" (`MATTR_RESIST_ALL_SET`, 390) is a percentage (`00F69B6F`).

| Sets | Effect |
| --- | --- |
| 1 to 12, 39 to 42 | None in the data |
| 13 to 24, armor A | 2 pieces +1, 4 pieces +1 and 10%, 6 pieces +2 and 10% |
| 25, accessories A | 2 pieces +1, 4 pieces +2 |
| 26 to 37, armor B | 2 pieces +1, 4 pieces +2 and 10%, 6 pieces +4 and 10% |
| 38, accessories B | 2 pieces +2, 4 pieces +4 |

## What the server does

It counts the worn pieces whenever it works out the equipment bonuses. That happens when the inventory changes, so putting on, taking off, breaking, repairing and signing in all update the values. The player receives them in `303D`.

## Inferred

- A broken piece neither counts nor gets the effect, as with all other bonuses of the server. The client counts it.
- "All resistance" covers every status that has a resistance option of its own. It works like those options and shortens the status.
- Other players see the real enhancement level of a piece, without the set level.

## Live check

1. Take off all pieces of one set and note the defence values in the character window. Put on one piece at a time.
2. At each step of the table the tooltip marks the step, and the values of all worn pieces of that set rise together. Compare the values in the item tooltips with the character window.
3. Take one piece off and check that the values fall. Put it on again.
4. Sign out and in. The values must be the same.
5. Let one piece break. The values fall. Repair it and they return.
