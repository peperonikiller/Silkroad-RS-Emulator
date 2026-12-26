# Auto-Skills after reconnect

Codex · Handoff · Priority 5 combat · Official 1.696 local interaction and reconnect verified.

**[Server PR #103](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/103)** · `fix/auto-skills-reconnect` from 9e7d4ab. Checked the [contributor board](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54). The task claim stayed local at owner request.

**Scope** Server only. The agent now sends one learned rank per skill group at world entry, excluding linked hits and revival effects. Shortcuts and 3555 Auto-Skills resolve earlier ranks against the same list. The projection omits invalid and overlapping assignments without rewriting storage. The existing 7554/B554 save flow is unchanged. The recovery probe now seeds the skill it saves.

## Reproduction and result

Before the patch, two exits with the same fault occurred during Auto-Skills editing. The last visible state after reconnect showed many repeated icons and Wolf Bite Spear Lv 9 at the first of four occupied attack slots, before Save. The expected result is to edit that slot and remain in game.

On the patched local server, use a disposable level 72 Chinese character outside town with Heuksal group 196 rank 9. Open SRO Macro → Auto-Skills → Configure Attack Skills with automation off and no macro weapons assigned. Save attacks 42, 55, 47 and 50 in slots 0–3. Restart to login and reconnect. All four appeared. Dragging the learned skill to the first occupied slot kept the panel open. Click to pick up and place Wolf Bite Spear Lv 9 (94 MP), then Save. Only slot 0 changed. PostgreSQL returned 708, 55, 47 and 50. After a second login the panel showed the four matching icons. Assigning the same skill again and cancelling a subsequent replacement left the saved list intact. Empty-slot placement also worked. No new dump.

## Matched local comparison

On a disposable level 72 character at Mt. Roc, match the learned groups, gear, expanded bag, hotkeys and saved macros. Start with both pets, Auto-Potion on, Auto-Skills and Auto-Hunt off, four attack slots and one buff. Leave the macro weapon slots empty. Active quests and exact monster timing were outside this comparison.

- With 9e7d4ab the official 1.696 client received 413 skill entries. Pick up Wolf Bite Spear Lv 9 from the first slot, swap, move and remove attacks, try duplicate and replacement assignments, switch tabs and cancel/reopen. The client exited during this sequence before Save. The read access violation at `sro_client.exe+0x50B981` matched the reported build and seven client stack frames. The exact triggering input remains uncertain.
- With the patched agent and the same starting data, the client received 45 learned skills and retained all four attacks. Three passes through the edits completed without another dump. The learned icon moved within the list, so the replay selected it by skill.
- A separate local protocol test swapped the first two attacks and received success for both the save and an identical repeat. PostgreSQL and a new login agreed on the order. The buff, six shortcuts and 31 inventory entries remained present. The earlier smaller fixture covers the official UI reconnect.

## Checks

- `cargo check --locked --workspace` and `cargo check --locked -p silkroad-agent --example recovery_probe` passed.
- `cargo test --locked -p silkroad-agent -p silkroad-protocol -p silkroad-agent-persistence --lib --bins` passed 1,089 tests with 191 ignored.
- Focused agent tests with `--include-ignored --test-threads=1` passed 11 character-select checks and two macro checks, including temporary PostgreSQL tables. With the installed 1.696 media the max-rank spear fixture yielded 46 learned entries versus 967 catalog rows in the old expansion.
- Local agent and gateway built and ran against a disposable migrated database. The full recovery PowerShell scenario was not run.

## Deployment

No migration, protocol revision or client update required. Build and restart the game agent when deploying, then reconnect for the new snapshot. No live deployment. The Rust client was left unchanged and untested per server-only scope. Check the original character after deployment.
