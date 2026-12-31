# Gathering with a quest item

Switch: `gathering` under `[game.systems]`, on by default. Some quest items take a moment before they work. The client shows a bar with the name of the quest, and the player can cancel it. Without the switch these items work at once.

Nothing here has been tried with the official client yet.

## Messages

| ID | Direction | Layout | Meaning | Address |
| --- | --- | --- | --- | --- |
| `30DA` | server | u32 quest, u8 seconds | Opens the bar. The quest must exist in the client data, or the client stops with an assertion | `00DE61B0`, `00ADBD40`, `00ADCEA0` |
| `70DB` | client | u32 quest | The cancel button. It does not close the bar | `00ADCB50`, `00D3CE20` |
| `B0DB` | server | u8 1, u32 quest | Closes the bar with "failed to collect". Only allowed while a bar runs (assertion `IsQuestCollectionDely`) | `00DE6090`, `005A4F60` |
| `B0DB` | server | u8 2, u16 code | One fixed text for every code. The bar goes on | the same |

All four are **read** from the client. The bar closes itself at its end (`00ADC0F0`) and sends nothing. So there is no message for a success: the new item is the answer.

`30DC` (`00DD9E30`) is a u32 that the client does not use and a u8. The value 1 starts action 0x80000020 of the own character. An older page called it an effect at an object, which is wrong. The server does not send it: only a live test can show whether that animation ends by itself.

## Rules

- The items are the crystals of 357 and 371, the essence of 140 and the pickaxes of 286. That these have the bar is **inferred** from their texts and their reuse times. No client file names the quests with a bar.
- All checks run at the beginning and again at the end. The item is used up at the end, together with its result.
- The server keeps the quest ID, item reference and original slot for the duration of the bar. The crystal and bell share the same item type, and quests 357 and 371 both use crystal 23342. A different tool in the slot cannot inherit a completed bar. Another stack of the same reference in that slot is equivalent.
- A cancel that arrives during loading or recovery receives no bar update. The server drops the pending collection without sending a close instruction to a window that may already be gone.
- Moving, dying, a teleport, a logout and giving up the quest end it. The item stays. Being hit does not end it (local choice).
- A second use while the bar runs is refused as busy (`181E`).
- In the last second the server no longer closes the bar, because the client's own bar may be over by then. A cancel is refused in that second. Moving away still ends the search without a message.
- Nobody else sees the bar.
- The pause between two uses is that of `itemdata.txt`: 10 seconds for the crystals, 5 for essence and pickaxe. Before, all had 10. It starts with the bar.

## Local choice

The length of the bar is not in the client data.

```toml
[game.gathering]
seconds = 3
```

More than 5 counts as 5, the shortest pause. 0 works like the switch.

## Test with the official client

1. Take 357 (level 95, Chinese) and use a crystal at the described place. A bar with the name of the quest runs for 3 seconds. Then one crystal is gone.
2. Use another one and press cancel at once. The bar closes with a text and the crystal stays.
3. Use another one and walk away. The same happens.
4. Use one and press cancel at the very end. The client must not close.
5. If the bag allows it, move the crystals out of their original slot before completion and put a different quest tool there. No item should be used or reward granted. Check both stacks and the quest after reconnecting.
6. Start a collection and travel while cancelling if the client permits it. Check that the loading screen finishes normally and the item remains.
