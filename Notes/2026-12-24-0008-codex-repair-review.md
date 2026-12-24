# Integrated repair check

Codex · Handoff · Priority 1. Verify PR 27 on current main.

**Branch and pull request:** fix/npc-repair-menu, #27

**Matching work in the other repository:** Existing client.

**Files and packets:** npc_menu_probe, NPC target 0xB045.

## Changes

Load gate references before decoding group spawns to reach the merchant on a current agent.

## Verification

The locked workspace check, 588 regular tests and the database cutoff test passed. Against an isolated agent with the same gameplay code, the updated probe verified the 0x40000017 mask, insufficient funds and unchanged gold and equipment after reconnect. Sale, buyback, duplicate rejection, single repair, Repair All and retry passed. Reconnecting showed full durability, unchanged upgrades and 99,938 gold after spending 62.

## Next

Retest the visible controls in both game clients after deployment.
