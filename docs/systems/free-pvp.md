# Free PvP

Switch: `free-pvp` under `[game.systems]`, on by default. While it is off, the request is ignored without a reply and no player can hurt another.

It lets players choose a team and fight players of other teams outside towns. It has not been tested with the official client yet.

## Messages

"Read" means that the layout was read completely from the client function at the given address. All numbers are little endian.

| ID | Direction | Layout | Evidence | Client address |
| --- | --- | --- | --- | --- |
| `7516` | Request | u8 team. `0` leaves | Read | `00D3FA30` |
| `B516` | Reply and push | `1`, u32 unique ID, u8 team, or `2` and u16 error | Read | `00DE2920` |
| `3041` | Push | u32 unique ID, u8 kind `2`, u8 action `1`, u8 seconds | Read | `00DB6ED0` |
| `3042` | Push | u32 unique ID, u8 kind `2` | Read | `00DB72D0` |

The cape byte in a character's spawn data shows the team to players who arrive later. Another byte, the first one after the guild and stall fields (`unknown_8a4`), holds the seconds that a running countdown still takes. The spawn reader (`00A114E0`) passes it at `00A11F1D` to `00A12B80`, which also takes the seconds of `3041`. It stores them with the current time. `00A10A80` then draws the bar over the character and clears the byte once that many seconds are over.

Errors: `8006` cannot start, `8008` cannot leave, `800A` cannot change the team.

## Teams

The Action window has a free PvP panel with five buttons (`00E8B270` to `00E8BE30`) and one to leave (`00E8AF00`). No item is needed.

| Team | Cape |
| --- | --- |
| 1 | Red |
| 2 | Black, called gray in the server |
| 3 | Blue |
| 4 | White |
| 5 | Yellow |

The team matters. The client only lets you attack a player when both have a team and the teams differ, or when both are yellow (`00A0D860`). The server uses the same rule and also refuses an attack on oneself.

## Rules

- A player can hurt another only if both have a team, the teams allow it and neither stands in a town. The server checks this in `hostile_action_allowed`.
- The check runs at the request, on the way to the target, at each swing, for area hits, repeated pulses, auras and summoned hawks, and again when damage is applied. A hit that is under way is lost when the target reaches a town or leaves free PvP.
- Everything that a player caused on another ends when the two may no longer fight: stun, bind, sleep, slow, damage over time and all other bad effects. This happens when either of them enters a town, switches free PvP off, joins the same team, teleports or logs out. The clients get the usual status update (`3057`) with the effects that are left. A player who teleports needs none, because their client loads the world again and the others remove them. Effects from monsters go on.
- A change takes effect after a countdown. Until then the old state counts, so nobody can leave a fight at once. Another request during the countdown cancels it. Death and teleports cancel it too.
- Party members can attack each other directly if their teams allow it. Area effects spare the party.
- The loser loses no items, no EXP and no durability. The winner gets no loot, EXP, quest credit, berserk points or unique kill.
- The team stays after death and after a teleport. It is off after a new login.
- Monsters behave as before.
- Attack and [fellow pets](fellow-pets.md) go when the cape comes and cannot be called with it (`18B9`).
- Players can only hurt monsters and allowed opponents. Pets and NPCs cannot be hurt. Target support never hands over a player.

## With other systems

- A stall stands in a town, so its owner is safe there. Leaving the place or dying closes it.
- An open trade or a pickup pet gives no protection outside a town. Otherwise it would be a way out of a fight.
- Death ends a trade and closes a stall and the guild storage. The bags are free again at once, or after a save that is already running. A trade or a purchase that is being stored still completes. New consignment requests of a dead player are refused.
- A player with a team may answer a guild recall. Moving, casting or taking damage interrupts the recall. The recall scroll itself only works in a town, and the team stays after the teleport. Regular town returns continue through nonlethal damage and block movement and potion use until cancellation or arrival.
- Guild and party members on different teams can attack each other directly. Area effects spare the party, but not the guild.

## Local choices

- The countdown takes 10 seconds in both directions. The client shows any number the server sends.
- After a cancelled countdown the next request waits one second.
- Area effects spare the party. The client has no party rule for free PvP.
- The rules for trades, pets, recalls and guild members above. The client has the texts "You cannot trade during the battle." (6099) and "You cannot use the stall during the battle." (6091), but none that protects a trading player.
- Weapons and armour do not wear in a fight between players.

## Unknown

- The original countdown length and whether the original server refuses a change during combat.
- The countdown for a job outfit uses the same bar, but the server does not put it into the spawn data. Somebody who arrives in the middle of it does not see it.
- The server has no reflected damage. If it is added, it must pass the same check.

## Test with the official client

1. Take players A, B and C outside a town.
2. A chooses red. A, B and C see the countdown and then the red cape. A player who comes into view during the countdown sees the rest of the bar.
3. B chooses blue. A and B can attack each other. C cannot attack either.
4. A walks into a town while B attacks. The damage stops. Stun, sleep, slow, poison and burns from B end at once, and both clients stop showing them.
5. A dies. The bag, the EXP and the durability stay the same. A comes back and still wears the cape.
6. C logs in again near A and sees the cape. A logs in again and wears none.
7. A chooses red twice in a row. The countdown stops.
