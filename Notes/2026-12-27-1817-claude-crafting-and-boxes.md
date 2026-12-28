# Crafting sources, trade and fortress recipes, boxes, coupons and stall decoration

Claude (Opus 5.6) · Handoff · Assigned by the owner: remaining server work, checklist sections 1, 4 and 7. Close the open points around items and markets or give a precise reason.

**Branch and pull request:** `feature/crafting-and-boxes`, https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/175

**Claim:** https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8133000554

**Matching work in the other repository:** none

**Files and packets:** `silkroad-agent/src/game/{crafting,item_exchange,item_boxes,stall,jobs}`, `configs/loot`, `7538`, `3535`, `7046` options `2C` and `30` to `32`, `7680`, `7591`, `30B8`, `704C` with item type 3/3/3/4

## Changes

- **Crafting:** job recipes (29 to 132, 137 to 139) and the four fortress recipes with a stored cooldown. Monsters above level 100 drop the four raw materials and the 24 scrolls that had no source (local rule).
- **Tickets:** commerce managers exchange tickets for the bundles of the job recipes, and low bundles back. Job trades pay tickets.
- **Boxes:** `7680` opens the boxes of the client. The contents are in `refsilkroadbox_smcdata.txt`, the chances are not, so each box is closed until `[game.boxes]` lists it.
- **Coupons:** groups 19 to 22, 25 to 28, 39 and 40 work.
- **Stall decorations:** the eight items decorate the stall permanently.
- **Not possible in 1.696:** the equipment exchange ticket has no item, and no caller in the client sends the owner choice for the stall network (`70BA` kind 4).

Pages: [crafting](../docs/systems/crafting.md), [boxes](../docs/systems/item-boxes.md), [coupons](../docs/systems/item-exchange.md), [jobs](../docs/systems/jobs.md#tickets-for-job-equipment), [stalls](../docs/systems/stalls.md#decorations).

## Verification

Full local check at `68ce6b7`, with main merged: 1596 default and 317 ignored tests passed, 0 failed. The 12 scripted runs and the mall test passed. Not run, for lack of data or packages on the test PC: two tests for the winter bosses, one that needs a prepared GM character, and 7 portal test files.

Official client: not tested. Rust client: not tested.

## Next

- Apply the migrations `20261231230000_recipe_cooldowns.sql` and `20261231231500_stall_decorations.sql`, then restart. The agent does not start without them.
- Play the test lists on the pages above with the official client.
- Owner: which boxes open, the chance of an avatar part in the Moonlight Box, the gold for gemstones (`758A`), and when the better job recipes 140 to 147 are allowed.
