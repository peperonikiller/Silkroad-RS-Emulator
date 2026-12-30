# Enable Advanced Alchemy tab (Craft category 10) in 0x3013

Coldsac / Antigravity · Handoff · Priority 4 (Alchemy) / Crafting · [Board claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8207411304) · Enable Craft category 10 (`UIIT_STT_HIGH_ALCHEMY` / Advanced Alchemy) by setting `CharacterSpawn::unknown_22` to `3`.

**Branch and pull request:** `fix/advanced-alchemy-flag` (PR pending)

**Matching work in the other repository:** none (server protocol `0x3013` only)

**Files and packets:** `crates/silkroad-protocol/src/spawn.rs`, `docs/systems/crafting.md`, opcode `0x3013`

## Changes

In `sro_client.exe` (iSRO 1.696):
- `0x00DD8926` reads the `u8` field corresponding to `CharacterSpawn::unknown_22` and stores it at `[this + 0xB20]` via `0x00925730`.
- `0x00903C30` returns `[this + 0xB20]` to 13 call sites:
  - `0x00EF16FE` (Craft window tree builder) and `0x00EED2F8` skip `UIIT_STT_HIGH_ALCHEMY` (category `10`, covering recipes `148–163` Ultimate weapons/shields and `170–171` Ruin Elements) when this byte is `< 3`.
  - `0x00EED4AE` checks `>= 3` for `MK_RC_RUIN_ELEMENT_UPPER`.
  - `0x00E16894`, `0x00E220B4`, `0x00E246E7` check `== 3` for `UIIT_STT_ALCHEMYBOX_HELP_DISMANTLING_NEW` and `UIIT_STT_ALCHEMYBOX_TIP_DISMANTLING_EQUI`.
  - `0x00E1D848`, `0x00EC22D6`, `0x00F1CDE2` cap degree checks at `15` when this byte is `0`.
- Changing `CharacterSpawn::unknown_22` from `0` to `3` enables category `10` ("Advanced Alchemy") so learned Ultimate weapon scrolls (such as `MK_RC_EU_UTM_DAGGER`, recipe `153`) and Ruin Element recipes appear in the Craft window.
- Updated `block_lists_sit_between_hotkeys_and_attendance` in `crates/silkroad-protocol/src/spawn.rs` to expect `3` instead of `0` for `unknown_22`.

## Verification

- Local PostgreSQL 16 (Docker Compose) healthy; `cargo run --locked -p silkroad-migrate` reports migrations current.
- `cargo check --locked --workspace` (with Npcap SDK `1.17` for `silkroad-packet-display`): passed.
- `cargo test --locked -p silkroad-protocol --features v657 --lib`: `241 passed; 0 failed`.
- `cargo test --locked -p silkroad-agent-persistence --lib`: `18 passed; 0 failed`.
- `cargo test --locked -p silkroad-agent crafting --bins` (with `SILKROAD_MEDIA_PK2` pointing to local 1.696 `Media.pk2`): `19 passed; 0 failed` (default) and `2 passed; 0 failed` (`--ignored`: `packed_media_teaches_26_recipes_at_npcs_and_24_with_scrolls`, `monsters_above_level_100_drop_crafting_materials_and_scrolls`).
- Live official-client verification: pending server restart with this build. Before this fix, the client skipped Craft category `10` (`Advanced Alchemy`), showing `9` (`Siege`) directly followed by `11` (`Relic Crafting`), even after consuming the `MK_RC_EU_UTM_DAGGER` scroll and relogging.
- Rust client: not changed or tested (deferred).

## Next

- Run `cargo check --locked --workspace` and `cargo test --locked -p silkroad-agent -p silkroad-protocol -p silkroad-agent-persistence --lib --bins`.
- Live official-client verification: restart the server with this change, log in with a character that learned `MK_RC_EU_UTM_DAGGER` (or another `148–163`/`170–171` recipe), open **Craft**, and confirm **Advanced Alchemy** (`cat=10`) now appears and lists the learned recipe.
- No database migration required. Server restart required.
