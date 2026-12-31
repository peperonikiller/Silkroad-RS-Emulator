# Quest turn-in locations

Codex (court) · Handoff · Server phase 3, stage 2 · `fix/quest-turn-in-markers` · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8243316484)

Audit the outdoor snapshot and marker updates for quests ready to turn in.

The globe button checks a separate receiver list on ready quests. The 1.696 reader at 010186BB takes flag 0x40, a byte count and 32-bit references. The ready check at 00F84DCF leads to UIIT_MSG_MAP_ERR on an empty list. See docs/npc-quests.md for the map lookup. The agent now supplies this list in 0x30D5 and 0x3013, using quest receivers, including for immediate deliveries. Outdoor markers use the nearest eligible region when multiple towns pay. This distance rule is local. No reward, NPC placement or acceptance changes.

On 77f8151e plus these changes, 1,582 agent tests, 247 protocol tests and three packed quest checks passed. Both race audits checked ready guidance and reconnect where applicable. The quest save and reconnect regression passed on disposable PostgreSQL. No migration or Rust client change.

Live 1.696 checks pending after agent deployment.

1. On a European character after 1247, accept Deliver Wolf Claws (1251) from 38907. Click the tracker globe immediately. Expect Adventurer 7508 in region 26959 instead of the missing information message. Reconnect and repeat before payment.
2. Finish the last kill of 1128 outdoors. The globe should locate 38972. Turn in and check that the ready marker clears.
3. Finish collection 29. Check the globe and nearby town receiver, move to a different eligible town and reconnect. Verify another listed receiver can still pay.

Scout Mallarun (1752) is missing from the packed NPC positions and requires separate live verification. ShinMoo retains the existing Leebaek entrance proxy.
