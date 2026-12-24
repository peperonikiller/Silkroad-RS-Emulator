# Crafting

Switch: `crafting` under `[game.systems]`. While it is off, the requests on this page are ignored without a reply and the NPC menus look as before.

It lets a player learn recipes at the accessory NPCs and craft with them in the Craft window. It needs the migration `20261227000014_crafting.sql`. It has not been tested with the official client or against a database yet.

## Messages

"Read" means that the layout was read completely from the client function at the given address. All numbers are little endian. "Text" is a byte string with a u16 length. Slots are raw bag slots, so the first bag slot is 17.

| ID | Direction | Layout | Evidence | Client address |
| --- | --- | --- | --- | --- |
| `B045` | Reply | NPC menu bit `2A` shows "Learn Recipe" | Read | `00D16A90` |
| `7046`, `B046` | Both | option `2A` opens the recipe window | Read | `008913B0` |
| `7534` | Request | u32 NPC, u32 recipe, text recipe code | Read | `00D42430` |
| `B534` | Reply | `1`, u32 recipe, text, or `2` and u16 error. On success the client adds the recipe. The server sends the recipe code as the text, which is inferred from the request | Read | `00DFE1E0` |
| `3535` | Push | u8 count, then u32 recipe and u32 cooldown seconds | Read | `00DF8680` |
| `7538` | Request | `1`, u32 recipe, text recipe code, u8 count and slots, u8 number of crafts | Read | `00EE1460` |
| `7538` | Request | `2` cancels | Read | `00D42270` |
| `B538` | Reply | `1`, `1`, u8 success, u8 count of u8 slot and u16 total, u8 count of u8 slot and u16 rest | Read | `00DFF680` |
| `B538` | Reply | `1`, `2` cancelled, or `2` and u16 error | Read | `00DFF680` |

The error texts are category `23` in `00CD6ED0`: `8803` level too low, `8804` not enough gold, `8805` no such recipe, `8806` learned already, `8807` condition not met, `8808` unknown error, `8810` bag full.

The first list of a finished craft may only name slots that show an item already, because the client reads that item. The server sends results with `B034` first and leaves this list empty. The second list carries the materials.

## Rules

- Recipes, fees, materials, amounts and chances come from the `refalchemy_mk` tables in Media. Three NPCs teach the same 26 recipes: 24 socket stones, 18 of them free and 6 for 80,000 gold, and two ruin elements for 100 and 500 million gold.
- Learning needs the selected NPC in range, the level of the recipe and its gold. The fee and the recipe are one transaction.
- A craft needs one item in each slot. Every item must belong to a material group of the recipe, and each group must be filled exactly. The same item, or two grades of the same element, cannot be used twice. The client has the same checks in `00EE07E0`.
- One craft takes the time in the recipe data, 3 seconds for these recipes. The materials stay in the bag until then. After that, the server checks them again, rolls the result and stores materials and result in one transaction. The next craft of a series starts only after the previous one is stored.
- A failed roll uses the materials. Refusals and cancelled crafts use nothing.
- The space for the best result is checked before the roll.
- Death, a return scroll, casting, a teleport, an open exchange and a logout stop the series. A craft that is already being stored still completes.
- A used pet scroll is never accepted as a material.

## Local choices

- Every row of a result group is rolled on its own. The socket stone groups list the stone with a chance of 1.0 and again with 0.25, which is read as one certain stone and a chance for a second one. The ruin elements have one row with 0.2.
- Column 9 of the recipe table is read as the level needed to learn the recipe.
- Moving does not stop a series.
- The recipe list is sent after each loading screen and again when an NPC opens the window, because the client drops the list while it has no recipe window. A repeated entry changes nothing in the client.

## Not built

- Recipes that are learned from a scroll (item type 3/3/11/11), such as the Ultra Smith weapons. The reply `B04C` for such a scroll was not read completely.
- Trade and fortress recipes, and recipes with a cooldown. No NPC in the data teaches them.
- Recipes that pick one result from a list, such as the holy relic.

## Test with the official client

1. Turn the switch on and apply the migration. Talk to the accessory NPC in Jangan. "Learn Recipe" should be in the menu.
2. Learn a recipe. Check the gold, then try the same recipe again.
3. Open Craft in the Action window. Place two different elements and the craft material. Start a series of three.
4. Check the materials and the stones after each craft. Cancel in the middle of the third.
5. Fill the bag and start again. The client should show the text for a full bag.
6. Log out and return. The recipe must still be there. Look at the Craft window before talking to an NPC.
