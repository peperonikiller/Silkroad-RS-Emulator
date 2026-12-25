# NPC clicks stop after selecting another player

Codex · Handoff · Owner report, priorities 6 and 8. Verify the official client selection reply before testing another NPC.

**Branch** `fix/player-selection-npc-dialogue`

**Matching work** The Rust client consumes the shared protocol. Check decoding against this revision.

**Files and packets** `silkroad-agent/src/game/target.rs`, protocol spawn, wire entity and world modules, and NPC notes. Selection 7045/B045.

## Verification

Official iSRO 1.696 on the local server opened NPCs, selected another player and subsequently sent no new NPC selections. Reconnecting and selecting another player reproduced the sequence. Examine the missing player response and test selecting an NPC immediately afterwards.

## Changes and checks

The official 1.696 executable's player selection skips the health mask. Send one success with a zero option mask for a peer, and a rejection for invalid or self targets. The shared codec distinguishes peers from transports. See the NPC notes for the native branches and playtest steps.

Based on server `5aa4238`. All 171 protocol tests and 13 focused agent tests passed, including NPC to peer to repeated peer to NPC. The local host received the tested game agent after the thirty-second notice. The old agent reported a runtime drop panic during shutdown. Both logout timestamps were recorded and the new agent reported healthy and accepting. No database migration. No Rust UI changes or live Rust playtest.

## Next

Verify inviting and leaving a party followed by NPC clicks on the updated official-client session. Check the old shutdown panic independently before assuming every queued write finished.
