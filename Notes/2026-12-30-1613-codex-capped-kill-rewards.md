# Fill the EXP bar at the level cap

Codex (Marsh / Reed) · Handoff · Phase 1, stages 1–3. Owner requested a full final bar.

[Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8236282325) · `fix/full-exp-at-level-cap` · [PR #258](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/258)

## Changes

The server used to discard all character EXP from the first kill after reaching the configured cap. In `game/exp.rs`, bound the award by the room left through the final level before recording the 0x3056 gain. Keep skill EXP, SP conversion and the existing level limit. Use the optional level requirement in `world/data.rs` so a missing table in isolated quest tests cannot cause a panic.

## Verification

Official 1.711, local server and existing PostgreSQL, Dec 30, 2026. Compared the character panel and reward messages with saved progression using keyboard, mouse and screenshots.

- Before the fix on `ffc80733`, start one EXP short of 110 or 140 with the corresponding cap. A normal Niya Hunter gave 45 EXP and left 44 in the final bar. Further kills left it at 44 while skill EXP continued.
- On the patched agent based on `8780663f`, start 52 EXP short of the full level 140 requirement with 395 skill EXP and 12 SP. Three normal Niya Hunters gave 45, 7 and 0 character EXP and 2 skill EXP each. Saved level 140, 578,982,029,973,906 EXP, 13 SP, 1 skill EXP and three unspent points. Reconnecting retained the exact total.
- The client displayed 99.99% at full, briefly announced level 140 again and showed one EXP short until reconnect. Its numeric total then matched the requirement. No new level or stat award was recorded.
- A monster death in Shambhala took 11,579,640,599,478 EXP. The character kept level 140 and had 567,402,389,374,428 EXP (98%) on return to town.
- On `a99d90fe` the next Niya Hunter after reconnect awarded 45 EXP and 2 skill EXP, saved as 567,402,389,374,473 EXP and 3 skill EXP at level 140.

The workspace check passed. Standard agent, persistence and protocol suites passed 1,799 with 374 opt-in checks skipped. A separate serial run passed 19 focused EXP and death checks including local Media, cap 110 and 140, the Hebe replay and partial refills.

## Next

Restart the agent to deploy. No migration or matched client change. Verify the native percentage and repeat notification on 1.696 and compare with live iSRO. Rust client work remains deferred. [Low-EXP deaths](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8236966146) are handled separately.
