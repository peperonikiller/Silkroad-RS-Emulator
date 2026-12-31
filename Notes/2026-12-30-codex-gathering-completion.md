# Gathering completion

**Handoff** · Codex (court) · Server phase 3, stage 2 · `fix/quest-gathering-completion` · Bind a completed gathering bar to its original quest and item. Files game/gathering.rs, game/berserk_quests.rs, game/gathering_tests.rs and docs/systems/gathering.md. No client or service changes.

[Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8239604085) · Base ef006776 · [Draft PR #267](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/267) · Implementation ae1339b2. The locked offline workspace check passed with warnings.

The three-second gathering bar now retains the original quest, slot and item reference. A different tool cannot inherit the elapsed bar, even with identical item type bytes. The completion must still belong to a gathering action. A cancellation queued before a map change no longer sends B0DB while the player is loading or recovering.

No new packets, migration, rates or timing changes. A new agent build is required. No services were changed. Another stack with the same item reference in the same slot is equivalent.

## Verification

The offline agent suite passed 1,549 tests with 375 skipped. All nine gathering cases passed, including crystal-to-bell replacement, a completion for the other crystal quest and a cancel during loading. The harness uses simulated quest persistence. No live database or official-client verification.

## Official client checks pending

1. On quest 357, use crystal 23342 between the pagodas and let the bar fill. Verify one crystal consumed, including after reconnect.
2. If inventory movement is allowed during the bar, replace the original slot with a different tool. Expect no reward, extra action or consumption.
3. Try cancelling as travel begins. Expect normal loading and no item loss. Compare ordinary cancellation while standing still.
