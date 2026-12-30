# Crafting

Switch: `crafting` under `[game.systems]`, on by default. While it is off, the requests on this page are ignored without a reply and the NPC menus look as before.

It lets a player learn recipes at the accessory NPCs or from recipe scrolls and craft with them in the Craft window. It needs the migrations `20261227000014_crafting.sql` and `20261231230000_recipe_cooldowns.sql`. It has not been tested with the official client or against a database yet.

## Messages

"Read" means that the layout was read completely from the client function at the given address. All numbers are little endian. "Text" is a byte string with a u16 length. Slots are raw bag slots, so the first bag slot is 17.

| ID | Direction | Layout | Evidence | Client address |
| --- | --- | --- | --- | --- |
| `B045` | Reply | NPC menu bit `2A` shows "Learn Recipe" | Read | `00D16A90` |
| `7046`, `B046` | Both | option `2A` opens the recipe window | Read | `008913B0` |
| `7534` | Request | u32 NPC, u32 recipe, text recipe code | Read | `00D42430` |
| `B534` | Reply | `1`, u32 recipe, text, or `2` and u16 error. On success the client adds the recipe. The server sends the recipe code as the text, which is inferred from the request | Read | `00DFE1E0` |
| `704C` | Request | An ordinary item use with the slot and the item type `3/3/11/11`, nothing else. The type is the packed word of the item. Its low four bits are flags, for example of cash items. The server compares only the type and answers with the whole word | Read | `00885220` |
| `B04C` | Reply | `1`, u8 slot, u16 rest, u32 item type, or `2` and u16 error. For this item type the client only changes the stack | Read | `00DAABA0` |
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
- 24 recipe scrolls teach the 16 Ultra Smith weapons and shields and the eight materials for them. The scroll names its recipe in its first parameter. The scroll and the recipe are one transaction. Then `B04C` empties the slot and `B534` adds the recipe, because the client does not learn it from `B04C`.
- The 16 Ultra Smith weapons and shields (recipes `148`–`163`) and the two ruin elements (`170`–`171`) live in Craft category `10` (`UIIT_STT_HIGH_ALCHEMY`, "Advanced Alchemy"). In 1.696, the client hides that category unless `0x3013`'s `unknown_22` byte (`[this + 0xB20]`, read at `0x00DD8926` and returned by `0x00903C30`) is at least `3` (`0x00EF16FE`, `0x00EED2F8`, `0x00EED4AE`). The server sets `unknown_22` to `3`.
- A scroll is refused with `187B` when the recipe is known, `186C` when the level is too low, `181E` when the bag is held, the player is dead or the recipe list is not loaded, and `1803` for a scroll whose recipe is not supported.
- A craft fills every slot of the recipe once. The number of slots comes from the client (`00EE3700`). In a group of kind 1 every material has its own slot and all are needed. In a group of kind 2 there is one slot for each degree of element, and any element of that degree fits. Other materials of kind 2 share one slot. The amounts agree with `refalchemy_mk_tooltip.txt`, except that the tooltip of the mystic powder names another piece than the material table. The server follows the table, as the client window does.
- One craft takes the time in the recipe data, 3 seconds for all of these recipes. The materials stay in the bag until then. After that, the server checks them again, rolls the result and stores materials and result in one transaction. The next craft of a series starts only after the previous one is stored.
- A failed roll uses the materials. Refusals and cancelled crafts use nothing.
- The space for the best result is checked before the roll.
- Death, a return scroll, casting, a teleport, an open exchange or stall, a stall or consignment purchase and a logout stop the series. A craft that is already being stored still completes.
- A used pet scroll is never accepted as a material.
- A result group of kind 2 brings exactly one of its rows, by weight. All job recipes have this kind. There must be room for each possible result before the roll.

### Job recipes

Recipes 29 to 32 and 137 to 139 make Shining Stones and take job equipment apart. Recipes 33 to 82 make the equipment of a hunter, 83 to 132 that of a thief. Each takes a bundle and Shining Stones of its grade. No NPC and no scroll teaches them (way 3 in column 12). The help of the client says that recipes "can be learned automatically as the character level or the profession level increases".

- A character with a job knows the shared recipes and those of its own job. They are not stored, and `3535` names them. After a change of job the server refuses the old ones, but the client shows them until the next login.
- Bundles come from [tickets](jobs.md#tickets-for-job-equipment), blue and black stones from job trades, and the destruction stones from the shops.

### Fortress recipes

Four scrolls from the shops teach recipes 133 to 136, two siege scrolls and two flags. Column 13 is a cooldown: 3 hours or 1 hour. The time at which a recipe can be used again is stored in the transaction of the craft. So neither a second request nor a new login shortens it, and a series ends after one craft. `3535` then names the recipe again with the seconds left, which starts the countdown of the client (`00EF0890`). The flags and the siege vehicles work in the [fortress war](fortress-war.md).

### Where materials come from

| Item | Source |
| --- | --- |
| Elements, pieces and ruin elements | Dismantling |
| Craft material, destruction stones, everything for the fortress recipes | Shops in the client data |
| Roc's Heart, Shining Meteorite, Aurichalcum, Fairy Wing | Local rule: monsters above level 100 drop them |
| The 24 recipe scrolls of the Ultra Smith | Local rule: monsters above level 100 drop them. 14 of them are also in the [recipe box](item-boxes.md) |

The client data has no source for the last two rows. The pools `crafting-materials` and `crafting-recipes` are in `configs/loot/base.ron`. An ordinary monster drops one to three materials with a chance of 3 percent and a scroll with 0.05 percent.

## Local choices

- Every row of a result group is rolled on its own. The socket stone groups list the stone with a chance of 1.0 and again with 0.25, which is read as one certain stone and a chance for a second one. The ruin elements have one row with 0.2.
- Column 9 of the recipe table is read as the level needed to learn the recipe.
- Moving does not stop a series.
- A crafted weapon has the lowest stats, no plus and no blue options, like equipment from a merchant. The original roll is unknown.
- The level column of the scrolls has the type -1, which is read as no requirement. The recipes ask for level 1.
- A lesson needs a teaching NPC in range, but no target. The recipe window hides the dialogue (`008913B0`), and the client then sends `704B`, which clears the target long before the player presses "Learn". Until 28 December the server asked for the target and refused every lesson.
- The recipe list is sent after each loading screen and again when an NPC opens the window, because the client drops the list while it has no recipe window. A repeated entry changes nothing in the client.

## Not built

- Recipes 140 to 147, the "Middle" and "Highest" variants of the shared job recipes. They cost the same as the plain ones and bring much better results. When a character may use them is not in the data.
- Recipe 172, the holy relic. No NPC and no scroll teaches it, and the client hides its category unless the server turns it on for the country.

## Test with the official client

1. Apply the migration. Talk to the accessory NPC in Jangan. "Learn Recipe" should be in the menu.
2. Learn a recipe. Check the gold, then try the same recipe again.
3. Open Craft in the Action window. Place one element of each degree that the window lists and the craft material. Start a series of three.
4. Check the materials and the stones after each craft. Cancel in the middle of the third.
5. Fill the bag and start again. The client should show the text for a full bag.
6. Use a recipe scroll for an Ultra Smith weapon. The scroll disappears and the recipe is in the Craft window. Use a second scroll of the same kind. It is refused and stays.
7. Craft it with all four materials. Three materials must not start a craft.
8. Log out and return. The recipe must still be there. Look at the Craft window before talking to an NPC.
9. With a job, log in and open Craft. The job recipes must be listed. Make a Shining Stone from a blue and a black stone, then one piece of equipment from a bundle.
10. Use a fortress scroll, craft once and try again. The window must show the countdown. Log in again. It must go on.
