# Jobs

Switch: `jobs` under `[game.systems]`. The switch does nothing yet. No request is handled and no migration was added. This page records what the client's code shows, so that the next step does not start from zero.

## What works today

A player chooses hunter or thief once on the character screen. The choice is saved per account and server in `user_servers.job` (1 hunter, 2 thief). See `silkroad-agent/src/login/jobs.rs`. The job is not shown in the world.

## Messages read from the client

7533 starts with an action u8 and the NPC u32. B533 (00DC89C0) starts with the action u8 and a result u16. A result of 1 is success and anything else is an error code. The client stops on an unknown action.

| Action | Meaning | More in the request | More after a success | Sender |
| --- | --- | --- | --- | --- |
| 1 | Leave the job. The client then clears its job | None | None | 00D41510 |
| 2 | Create or change the alias | Alias, text | Alias, text | 00D413B0 |
| 3 | Raise the job level | None | Level u8 | 00D412E0 |
| 4 | Open the investment window | None | None | 00D41050 |
| 5 | Invest | Slot u8 | None | 00D41120 |
| 6 | Settle the investment | None | None | 00D41210 |
| 7 | Start a target trade | None | None | 00D415E0 |
| 8 | Finish a target trade | None | None | 00D416B0 |

After a successful action 5 the client looks for another matching item and sends action 5 again by itself. The server must accept one item for each request.

## Why nothing is sent

- **The job fields in the player's own spawn data are in a different order from our struct.** The client (00A114E0) reads the alias, two u8, the job type, two more values and then the job level. `JobInformation` writes the two u8 before the name and the level before the experience. Today every field is zero, so the bytes are the same. The sizes of the two middle values must be read, and the struct corrected, before any of them is filled.
- The number for each job in that field is not confirmed. `JobType` lists trader 1, thief 2 and hunter 3. The character screen uses hunter 1 and thief 2.
- Without a correct job in the spawn data the client cannot know that the player has a job. Which NPC then offers alias, level and leaving has not been read.
- The error codes that the client can show for B533 have not been listed.
- The price and waiting time for leaving, the experience for each job level, and the rules for investment and target trades are not known. Leaving would also reset a choice that belongs to the whole account.
- Trade runs need transports with cargo. See [companions](companions.md).

## Player combat

Combat between hunters and thieves stays blocked. Players can hurt each other only when both turned on free PvP and both are outside towns. A job must not change that.

## Next step

Read 00A114E0 at instruction level for the sizes, correct `JobInformation` with a codec test, and find where the NPC menu checks the job (object offset `4274`). After that, action 2 can be built first, because its request, reply and meaning are complete.
