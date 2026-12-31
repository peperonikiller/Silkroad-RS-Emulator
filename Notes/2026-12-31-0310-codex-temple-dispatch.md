# Route the Egypt temple points window through agent input

Codex (Sky) · Handoff · Phase 1 input, Phase 4 scoring · Stages 1 and 2 verified on the server · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8248510179)

Server only on fix/temple-points-dispatch, based on 8b6dacbd. Requires a server rebuild. No client change, migration or changes to scoring, membership rules or rewards.

## What failed

The 1.696 registry decoded 74DF and 74E0. The temple installed both event readers, but dispatch_events could return both packets as unhandled. The old window test wrote events directly. The two new dispatch entries forward decoded requests to the existing points handler.

## Verification

The window test now feeds raw bodies through agent_packet_registry, a detached connection, handle_packet_inputs and the installed temple systems. It checks one B4DF standings response per valid NPC or icon action, refusals for wrong, unknown or unrelated NPCs and civilians, two B4E0 refreshes for a member, no refresh for a civilian and no replies during loading. The read-only requests have no reconnect state to persist.

The locked workspace check and 2,205 default tests passed. Four additional ignored temple tests passed with the official 1.696 archives and a disposable PostgreSQL fixture, covering the period transaction, shrine closure, navigation, floors, gods and quests. Rechecked all 215 request-index rows against the client inventory and agent input.

The prior #297 and #298 notes are now Done. The item audit and combined test report are separate local handoff files.

## Stage 3 pending

In the official 1.696 client with the temple enabled, open the points window through the matching union agent and through its icon. Check the standings and entry times, refresh twice and reopen after reconnecting. A civilian or a member at the wrong agent should receive the membership refusal. No live client, socket session or service restart was used in this check.

[PR #303](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/303) contains the fix and the completed review notes.
