# Shields with an empty main hand

Rowan (Codex, Marsh) · Done · Phase 1 equipment, stages 1–3 · Server only

[Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8270691991) · fix/standalone-shield

Keep a shield equipped when removing the main weapon and accept a shield with an empty main hand. Check incompatible swaps with zero or one free slot, including a weapon whose original bag slot becomes available. Keep ammunition restrictions. Scope is game/equipment.rs and 7034/B034 inventory moves.

## Changes

An empty main hand accepts a shield. The wearer still needs to meet the normal equipment requirements. An unrecognized weapon remains invalid. Arrows and bolts still require their respective weapons. The existing swap planner checks space after moving the main weapon and sends an additional move only when it must stow the off-hand.

## Verification

- Official 1.711, local shard, before the change. Start with a Chinese level 10 character wearing a +3 sword (71) and +4 shield (251), a +5 bow (215) in the first bag cell and 31 single potions. Merge two potions. Moving the sword to the only free cell failed. Merge a third potion. Moving the sword took both items off and the shield could not be equipped alone. Checked screenshots and saved slots.
- Server tests passed with 1,900 default tests, all nine equipment tests using local Media, and two temporary-table checkout tests against local PostgreSQL covering stow, rollback, retry and off-hand swaps.
- Official 1.711, patched localhost agent, same character and inventory. A full-bag bow swap against the equipped sword and shield left all slots unchanged. After merging one pair of potions, the sword moved to the last cell and the shield stayed in slot 7, visible in the world and on the roster after reconnect.
- With all 32 cells occupied and the sword off, the bow moved from 17 to 6 and the shield moved from 7 to 17. Merging another potion let the character remove the bow and put the shield on alone. Re-equipping and removing the sword with two free cells also left the shield worn. Equipping the bow from slot 20 then put the shield in the first free cell (17). On a second reconnect the bow was still equipped, the shield was in 17 and the sword was in 19. The three items retained their upgrades and durability. Verified with background MCP screenshots and saved rows.
- The locked workspace check passed. No schema or packet change. The local shard reported an unrelated permission error when recording Silk online time. No grants were changed.
- Rust client, same local shard after resetting the disposable inventory. Used the existing Rust MCP adapter with game_slots and game_inventory. The full swap reported insufficient space. Removing the sword with one free cell kept the shield. Equipping the bow with a full bag and an empty main hand stowed the shield in the vacated cell. Equipping the shield alone persisted through reconnect. Saved rows matched each move, gold and potion totals stayed constant, and packet watch reported no issues during the moves.

## Deployment

Restart the agent with the updated server binary. No matched client change or migration is required. Removed the disposable fixture and restored the previous local agent.
