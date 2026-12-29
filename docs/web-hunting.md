# Botting from My characters

Open **Account**, choose a character, then choose **Botting**. Set the radius, time limit and stopping conditions. Save once to connect that character's controls. The agent reports status every few seconds while the character is in the world.

1. Choose where to train on the map or stand at your preferred center. Get off your mount, finish trading, and turn off the game's Auto-Hunt and Auto-Skills switches.
2. Choose basic attacks, the attack list saved in the game's macro window or a custom order of learned skills. You can set self buffs separately. The selectors show IDs and reference names. Numeric lists accept comma-separated IDs.
3. Choose monster ranks and optional filters. Search covers visible monsters inside the chosen radius. A wide radius does not reveal distant monsters or cause the character to patrol.
4. Choose an item pickup rule. Only drops still assigned to the character qualify. Trade cargo is excluded.
5. Set protection limits. A zero HP or MP threshold disables that check. Low HP, full inventory when configured, death, entering town, manual movement, changing to native combat automation or leaving the area stops the controller. The normal game rules for damage, death, cooldowns and loot apply.
6. Choose **Start hunt** to play online. **Stop** ends the hunt. The Activity tab counts requests, not confirmed kills or items received. Editing a saved setup affects the next hunt. Presets stay in this browser for this character and never start a hunt by themselves.

## Hunt offline

With active Premium Gold Time PLUS on the character, sign in to the website, save a training destination and choose **Start offline**. You can leave the game closed. If you are playing, **Hunt offline** disconnects the game window after confirmation.

Both options use one town return scroll from the bag, including eligible fast scrolls. The character then walks from the return town to the saved area. A missing scroll or interrupted return stops the start. A successful return spends the scroll even if the route later fails. Online shopping, selling and paid town shortcuts stay off. Keep the website open to monitor the character, or return later. Closing the browser does not stop it. **Stop** signs the detached character out. A fresh login does not replay a previous start. Wait for the old session to save before signing back in.

The character remains in the world, can be attacked and can lose XP. Choose HP and MP potions in Protection for offline healing. With both web slots off, you can opt into your enabled in-game HP and MP rules instead. Normal item rules consume matching medicine in the inventory. No automated resurrection or town resupply is included.

The active PLUS effect is checked by the agent on every update. PLUS expiry, the session limit (up to eight hours), loss of the control connection, or a server restart ends the offline session. Normal disconnection never opts a character into this mode.

## Field map and skills

You can set a training area while logged out, with or without Premium. Choose a map, then drag it beneath the gold circle. Arrow keys move the center by one metre, or ten with Shift. **Set** saves the selected center and radius immediately for this character. Save other edits separately. **Cancel** discards the preview. **Follow me** clears the saved center and uses your position at the next start.

With a saved center, an outdoor character outside the circle walks to training before attacking. An online town start requires an enabled Loop and a saved wilderness center. It starts with shopping and repair, skipping the return scroll. The outdoor map cannot select blocked centers, town destinations or dungeon entrances as routes into an instance. Walkability is checked on Start. Moving the map never reveals distant characters, enemies or drops.

During a hunt the map follows the character. Zoom with + and − and use Fit to reset. Gold marks monsters, red shows attackers, and green squares mark your own nearby drops. Point at a marker for its name, ID, health and distance. The training circle also limits pickup. Inside a dungeon the map uses signed local coordinates and a gold overlay sampled from the floor mesh every five metres. It is a guide to nearby terrain. Paths are checked separately against walls, doors and elevation.

### Cave hunts

In **Account → Botting**, choose the floor (for example **Jangan Cave · B1**), drag the map and press **Set**. Pick walkable ground on the desired deck. The server checks the route at start. Use **Follow me** to clear a saved center on the current map.

In Jangan Cave, web hunts skip trap statues by default. You can still choose one in **Only target these IDs**. An area attack can break a nearby statue even if you skipped it. See [Qin Tomb statues](qin-statues.md).

Each character has one dungeon center in addition to the outdoor center. The last destination you set is used for offline travel. Supported public routes can use dungeon entrances and floor gates. For a private instance, enter in game and start an online hunt there. Normal entry requirements, timers and PLUS restrictions still apply.

Town trips, shopping and automatic sales pause underground. Pack supplies before entering. Protection, skill rotation, drop filters and the hunt radius still apply. Check your monster allowlist for outdoor targets before starting.

### Skills and attributes

Sign out of the game and stop active hunts or stalls before spending points. Open **Skills**, select a mastery and check the next rank and SP cost. Save any rotation edits before learning. Raising an assigned skill in game or on the website updates the saved web rotation, including buffs, imbue and speed. Older browser presets are separate.

Use **+1 STR** or **+1 INT** to spend a single point. Automatic allocation starts off. Choosing STR or INT and confirming the hunt spends all available and newly earned points on that attribute once the hunter reaches training. Spent points are permanent.

In Skills, add learned attacks to the rotation or choose the saved game list. The controller skips unavailable ranks, rotates on the same live target and leaves basic attacks running between casts. Select one imbue for combat. Missing self buffs, speed, Devil’s Spirit and Berserk each have separate switches. A learned speed skill takes priority over a selected drug. Speed drugs consume real items. Ordinary cooldowns, gear and MP rules still apply.

Online and offline hunts check the path to each monster before attacking. A hunter can walk around a tree or fence within the training circle while keeping the selected skill queued. If the monster moves, the hunter adjusts the route. When there is no safe route or the hunter makes no progress for four seconds, the bot skips that monster for ten seconds and looks for another.

The first scheduled restart notice or Rusty restart countdown logs offline hunters out. A direct server shutdown also stops them. New offline hunts wait until the restart finishes or the countdown expires. Sign in and start a new hunt when you are ready. Hunts never resume automatically.

## Protection

Enable the HP or MP slot, choose a matching regular, leveling, Silk or Premium Silk recovery potion in your bag, move the slider and save. A slot uses only its chosen item when the bar falls **below** the percentage. Only the web slots selected for this hunt are reserved against automatic merchant sales. Use a stop limit lower than the corresponding slider. The server checks cooldowns and prioritizes manual item use. You can run out of potions. Each Silk bag is labeled separately from regular potions. Only the selected item ID is used, with no substitution or automatic Silk purchases.

Turn off in-game Auto-Potion when using web slots online. If left enabled, the game controls potion use online to avoid double dosing. Web slots work independently during PLUS offline hunts. They do not change the saved in-game macro.

## Loot categories

On the Loot tab uncheck any combination of alchemy materials, ammunition, equipment, tokens, gold, elixirs or event items. These exclusions override the item ID lists. A drop matching more than one excluded class is still skipped. Elixirs have their own control. The server checks both pickup requests and pet collection during the hunt. A pet's regular in-game range and settings can restrict it further.

## Quests and inventory

**Quests** shows the active journal while the character is in the world. Turn-ins appear first. Objective progress comes from the server and refreshes with status. Quests without a numeric objective use the in-game journal for instructions. Turning in a quest stays manual.

**Inventory** lists bag contents, quantities and unit prices. Choose **Sell** on one row to select every eligible stack of that item type, including future pickups. Use **Remove** to forget a rule even when the item is absent. Save settings to keep up to 100 rules per character. Loading a preset replaces the selection for review. Edits take effect at the next start.

Sales happen only during an enabled online supply trip, at the blacksmith before shopping. The controller skips worn items, enhanced and rare pieces, quest items, protected items, reserved supplies and items with no resale value. It rechecks the stack before each sale. The estimate covers current bag contents only. A later purchase failure will not undo a sale. Automatic sales are final. Review the listed item types and confirm again each time you start a hunt. Canceling leaves the hunt stopped. These sales never enter or displace the five manual buyback slots.

## Online supply loop

Use Loop to set desired **bag totals** for each potion size, arrows, return scrolls and red horses. Zero skips an item except for the emergency town scroll below. Select Abnormal State Potions by their 1.696 shop names. Normal Universal Pills are absent from the standard town catalogs.

Enable the loop and save before starting an online hunt. A confirmation covers the cost of authorized shopping, repair and travel during that session. Carry a town return before leaving the field. The fastest usable town return goes first, including Silk and Premium Silk. Quest and special-destination items are excluded. If no town returns remain, the loop buys one standard scroll in town even when the target is zero. A higher target still restocks that many standard scrolls. When a selected potion or arrow count falls to 10% or less, the agent initiates a trip. It waits for town loading, walks to the shops, buys the missing quantities with gold and requests Repair All at the blacksmith. Automatic visits use server-side orders at the merchant without opening a client shop window. The game receives bag, durability and gold updates after checkout. Manual clicks still open the normal shop. Stock and usable stack sizes vary by shop. Each completed purchase stands even if a later step fails.

Choose walking, a red horse or a Reverse Return Scroll. Reverse travel recognizes ordinary Silk, Premium Silk, mileage and event scrolls. It uses a separate scroll only if the last recall is inside the circle. Otherwise the return leg uses walking. The character returns to the original center to resume hunting. Leave the game connected. Manual movement, interrupted travel, blocked routes, unavailable items or failed transactions can stop the hunt. When **Planning walking route** appears, give the character a moment to find a path. A detour toward a gate or bridge may initially take you farther from the training circle. Each leg is checked before the character moves. The loop uses the outdoor navmesh, with a ten-minute timeout. It does not cross dungeons, ferries or teleport gates. Offline hunts ignore the supply loop.

## Stall

After saving once, stand still in town with the inventory free. Select Stall, give the shop a title, select up to ten tradable bag slots and set quantities. Each price is **the total for that listing**. Review the confirmation carefully. Use **Host offline** to disconnect once the shop opens. No premium effect is required to sell. Close the stall from the website before rejoining. A detached seller logs out on sellout, loss of the controller or shutdown.

The server compares each listing against its bag snapshot before locking the inventory. The regular stall code handles buyers, settlement and closing. A pending sale must finish before the inventory is unlocked.

## Operations

Apply `20261231210000_character_hunt.sql` before running the new agent or portal. The website role may change preferences and request commands, but the game agent owns the current session, entitlement, heartbeat and status. The server batches updates. The character ID, owner and server must agree. Freshness is checked for starts and a new game session invalidates old commands.

The client macro window still controls its own loop. [Native macro contract](automation.md). The account page sends independent commands. No change to the game executable or client archives is required.

For isolated tests, set `BOTTING_TEST_URL` to a disposable PostgreSQL database with a `rusty_website` role and run `node --test tools/smc/community/botting.test.mjs`. The test uses temporary tables and rolls back. Run the agent tests matching `macro_settings::hunt` and `offline_hunting` for command, filter, entitlement and disconnect behavior.
