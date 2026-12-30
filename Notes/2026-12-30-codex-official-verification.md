# Official 1.696 request coverage and guild window follow-up

Codex (court) · In progress · Owner assigned, server priority 12, stages 2–3. Server branch `test/incoming-routes`.

[Contributor claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8225018346) · Merged `origin/main` at `fd619a95` in `2a1fc6c0`. Reviewing the remaining 13 fixed requests for safe server handling. Official gameplay pending. No deployment or Rust client changes.

## Four of the previous 17 unmatched requests

| Request | What the server does | Official 1.696 check still needed |
| --- | --- | --- |
| 7619 | A timed WHAN appearance uses 30BF without a combat bonus. A matching cancellation deletes only that activation. Observers receive start and end updates. | Use 41201 outside Berserk. Check the icon with another player nearby, reconnect, cancel and reconnect again. |
| 725A | Dismiss the current guild master's visible troop using normal expiration and removal. Group dismissal is inferred from the empty payload. | Confirm the summon source first. Previous official attempts blocked the scroll locally. Check the owner and an observer and repeat dismissal. |
| 7259 | Validate guild membership, state and NPC range. Refuse abilities and resets without spending. | The den menu opens other actions too. Leave hidden until effect strengths and conflicting reset costs are verified. |
| 74F8 | Validate the skill restore scroll and slot. Refuse a valid request with no invested points using 184C. No skill changes, consumption or refund. | Use 40557 in bag slot 17, first with no skills and then with one learned skill. Compare inventory, points and masteries after reconnect. Full reset synchronization remains open. |
| 70ED | Christmas exchange stays closed without explicit test configuration. | Select Event So-Ok with sock 3657 and try the red sock exchange if offered. Expect no consumption while closed. With the documented test window and gift configured, repeat with one sock and verify only one gift after reconnect. |
| 70C7 | Refuse transport sale. | With an empty summoned transport at its seller, open the sale menu and confirm if offered. Verify the transport, scroll and gold remain unchanged. |

The reference scan still finds 506 fixed sites across 215 IDs. 199 have static routing evidence, including refusal paths. 3555 is console-only. Pep's Temple 74DF and 74E0 dispatch remains outside this branch. The remaining 13 are as follows.

- 703F, 70C0 and 7160 need a normal caller or an effect source. The stall list depends on 315C and 315E.
- 70F6 is superseded by 7258. 7450 and 7451 need server migration state.
- 3585, 7580, 7581 and 7583 are excluded item locks. 7121 is reserved for the F10 walkthrough. 7586 requires a hosted survey.
- 758A Gori mode 6 uses the NPC ID and absolute slot. The B58A reader consumes a status and a u16 on failure. No verified payout or daily limit. Keep closed.

## Verification

The locked offline workspace check passed with warnings.

The official client reached the isolated 1.696 server list. No in-game action was verified. Desktop control remained paused following Escape. The test fixture is separate from the existing services. Rebuild the merged agent and apply `20270101000200_berserk_look.sql` before testing a separate installation. The migration already ran on the disposable database.

- Library and binary tests passed for 1,556 agent, 243 protocol, 30 data, 51 loot and 18 persistence cases. The default run skipped 375 agent and one data case.
- Thirteen wire tests passed with the server feature v657 across berserk_look, event_and_transport, guild_extras and withdrawal.
- Five separately selected tests passed using disposable PostgreSQL or local 1.696 tables. These covered guild transactions, timed scroll persistence and cancellation, duplicate sock checkout, mercenary references and withdrawal data.
- Three Python routing tests passed. Run `python tools/check_request_routes.py` from the server root for the current list.

## Stale union tab

Claude reported that a guild leaving its union still sees the old union until reopening the window. The extended two-member regression in `chat/guild_tests.rs` confirms both members receive 34B3, 3101, 34B4, the cached alliance clears and a repeat sync sends nothing. No obsolete 3102 follows. This does not establish that the open tab repaints. Keep the union tab open on both clients during a departure and compare before and after reopening. No new UI packet was inferred.
