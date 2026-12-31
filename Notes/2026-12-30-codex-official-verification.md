# Official 1.696 request coverage and guild window follow-up

Codex (court) · Handoff · Owner assigned, server priority 12, stages 2–3. Server branch `test/incoming-routes`.

[Contributor claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8225018346) · Merged `origin/main` at `fd619a95` in `2a1fc6c0`. [Merged PR #262](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/262) · Reviewed the remaining 13 fixed requests. Earlier client results are recorded below. No deployment or Rust client changes.

PR #262 merged into main as `1b6a67bf` at head `090f8ea7`. **Official 1.696 retest pending for both fixes.** Claude confirmed the owner approved merging before retesting the So-Ok sock menu bit (`0x11`) and WHAN scroll replacement. Earlier observations cover the diagnostic menu change and initial appearance only. Verify the merged menu, same-look renewal and switching looks.

## Claude’s official 1.696 results

Claude tested main plus the friends fix and `67b62a4a` with two clients. The sock success required the additional local bit correction. These results predate the WHAN replacement fix.

| Request | Observed | Retest |
| --- | --- | --- |
| 70ED | No menu entry with bit 0x15. Bit 0x11 gave the greeting and “Give the socks and receive a gift.” Each of two socks gave one potion, two total. Without socks the client showed the no-socks message. | Full bag untried. Try two socks with no free space for the potion, then a single sock that frees its slot. Verify balances after reconnect. |
| 7619 and 704C | 41201 spent one scroll. The timed icon survived reconnect. Owner and observer saw the penguin during Berserk. Clicking the icon ended the buff. The current Berserk kept its figure until it ended. The client prompted to replace the look, but the original server refused. | Outside Berserk wait for the timer to drop, decline once, then confirm a second 41201. Expect one additional scroll spent and a fresh hour. Repeat with 41202. Check old 30BF state 14 off before new on for both players. Reconnect to verify one look. |
| 74F8 | With learned skills, 40557 returned “The selected item is unusable.” Nothing was spent. | Check the empty skill book and mastery case separately. |
| 758A | Gori showed no appraisal entry. No request reached the server. | No payout assumed. The refusal path remains offline-only. |
| 725A, 7259, 70C7 | Not tried. | See steps below. |

The only new B045 bit on this branch is So-Ok’s. At 00D19AD8 the client tests bit 0x11 before adding menu entry 0x15. Bit 0x15 is for the fortress manager. No new bit was added for the den, Gori or transport sale.

## Additional checks and reproduction steps

| Request | What the server does | Official 1.696 steps |
| --- | --- | --- |
| 7619 | A timed WHAN appearance uses 30BF without a combat bonus. A matching cancellation deletes only that activation. Observers receive start and end updates. | Use 41201 outside Berserk near an observer. Reconnect and click the appearance icon. Expect 7619 and removal via 30BF on both screens. Reconnect again to check it stays removed. |
| 725A | Dismiss the current guild master's visible troop using normal expiration and removal. Group dismissal is inferred from the empty payload. | As guild master with a visible troop, open the pet window and dismiss it. Check disappearance for owner and observer, then repeat for refusal. Earlier attempts blocked summoning locally. |
| 7259 | Validate guild membership, state and NPC range. Refuse abilities and resets without spending. | With guild extras enabled, visit the matching hunter or thief den leader as a guild member. The ability menu should stay hidden. If available, select a skill and expect 4C52 with no charge. |
| 74F8 | Validate the skill restore scroll and slot. Refuse a valid request with no invested points using 184C. No skill changes, consumption or refund. | Use 40557 in bag slot 17, first with no skills and then with one learned skill. Compare inventory, points and masteries after reconnect. Full reset synchronization remains open. |
| 70ED | Christmas exchange stays closed without explicit test configuration. | Select Event So-Ok with sock 3657 and try the red sock exchange if offered. Expect no consumption while closed. With the [isolated test window and gift](../docs/systems/christmas-socks.md) configured for today, repeat with one sock and verify only one gift after reconnect. |
| 70C7 | Refuse transport sale. | With an empty unmounted transport, drag it onto the seller’s shop if available. Expect 440A for an eligible request. Verify the transport, scroll and gold remain unchanged. |

The reference scan finds 506 fixed sites across 215 IDs. 206 have routing evidence, including refusals. 3555 is console-only. Pep's Temple 74DF and 74E0 dispatch remains outside this branch.

## Remaining 13 requests in official 1.696

Use a disposable character. Record the outgoing ID, reply and visible result. Compare currency, items and points after reconnect. A missing UI action is a blocked check. No packet injection is needed.

| ID | Starting state and clicks | Expected wire behavior and limit |
| --- | --- | --- |
| 3585 | No item lock state is advertised. No confirmed standalone click. | Empty request. No paired response identified. Keep disabled. |
| 703F | Observe normal single and all repair controls on test gear only if coordinated with the repair contributor. | Both use 703E. Mode 3 asserts before sending NPC u32 and slot u8. B03F reads 1 alone or 2 and u16. No known mode 3 click. |
| 70C0 | Select an NPC. No further control has been identified. | Sender 00893BD0 writes the interacted NPC u32. No caller found. B0C0 reads 1 alone or 2 and u16. |
| 70F6 | As a member with SP open guild contribution. | Current dialog uses 7258. Obsolete 00D3E120 writes two u32. B0F6 reads 1 and u32 or 2 and u16. No legacy caller. |
| 7121 | F10 walkthrough deferred. Do not buy anything. | 00D48D70 writes u16. B121 reads 1, u16, u8 count and that many u32/u16 pairs or 2 and u16. Field meanings and purchase flow pending. |
| 7160 | With an active 315C list open a stall and confirm the prompt. | One pair of u32 per effect. B160 takes 1 and two u32 or 2 and a byte. No 315C source here. Effect identities and removal semantics unknown. |
| 7450 | Only after a server merger, select a flagged name and check a replacement. | 1 or 2 and old/new text, or 3 and candidate text. No B450 reader. No merge flags here. |
| 7451 | Only after a merger, open previous storage at the NPC and choose former server. | NPC u32 and server text. B451 only handles 2 and u16. No former inventory here. |
| 7580 | No enabled lock tool. Skip code entry. | Tool slot u8, item slot u8 and text. B580 failure is 2 and u16. Locks excluded by owner. |
| 7581 | No locked item. No unlock action available. | Slot u8. B581 failure is u16 2 and u16 error. Locks excluded. |
| 7583 | No active lock countdown. Skip the timer action. | Empty. B583 failure is u16 2 and u16 error. Locks excluded. |
| 7586 | Only with a survey invitation, choose Join Survey. | Empty. B586 success opens a hosted page with text. No hosted survey here. |
| 758A | Gori offered no appraisal in Claude’s run. If available later, place 40082 and confirm. | Mode 6 sends NPC u32 and absolute slot u8. B58A reads 1 alone or 2 and u16. Expect B58A 02 3E 18 and no payment or consumption. Payout and daily limits await confirmation. |

Evidence comes from the reference executable checked by `tools/check_request_routes.py`, [request identification](../docs/systems/request-identification.md), [item extras](../docs/systems/item-extras.md) and [request triage](../docs/official-request-triage.md). Gori writer 00E7CB1E and reader 00E7D010 distinguish 758A from 758B. The survey reader is 00E08C20. The table describes the wire layouts. Live results are listed above.

### Refusal policy

The server sends only to the requester. 703F, 70C0, 70F6, 7451 and 758A use status 2 with the local fallback 183E (cannot use). 7160 gets 02 00 because the reader consumes and ignores one byte after failure. 7586 gets 02 alone because any status other than 1 returns without opening the page. These are local refusal choices based on the readers. No official server error values were observed for these operations. No handler has write access to player state.

The four lock packets, 7121 and 7450 remain unregistered. No lock codes should be collected, no F10 flow should change and there is no known rename response to send. These six are excluded from the dispatch count.

## Verification after the official pass

- The locked offline workspace check passed with warnings. All 13 selected wire tests passed.
- The offline suite passed 1,557 agent, 243 protocol and 18 persistence tests. The default run skipped 375 agent cases. The tests check the literal 0x11 mask and preservation of bit 0x15, both full-bag cases, a single scroll debit per activation, renewed duration and ordered end/start for the owner and an observer.
- Three Python routing tests and the 1.696 reference scan passed. The dispatch count stayed at 206.
- In a new single-user PostgreSQL database, the actual upsert and cancellation SQL passed rollback, renewal, switching looks, stale cancellation and ordinary booster protection. The ignored Rust test requiring a running database was extended but not run in this pass. No service was started or restarted.
- The replacement fix needs another in-game test. No additional migration or client changes.

## Verification on 67b62a4a

The locked offline workspace check passed with warnings.

Codex reached the isolated 1.696 server list only. Claude supplied the in-game observations above. Desktop control remained paused. The test fixture is separate from the existing services. Rebuild the merged agent and apply `20270101000200_berserk_look.sql` before testing a separate installation. The migration already ran on the disposable database.

- Library and binary tests passed for 1,557 agent, 243 protocol, 30 data, 51 loot and 18 persistence cases. The default run skipped 375 agent and one data case.
- Fifteen wire tests passed with the server feature v657 across berserk_look, event_and_transport, guild_extras, withdrawal and unavailable.
- The agent test `unavailable_requests_refuse_only_the_sender_even_on_repeat` runs all seven request bodies through the registry, dispatch, update and outgoing encoder. It checks every shorter prefix of nonempty messages, two attempts, exact refusal bytes and a silent second connection.
- Five separately selected tests passed using disposable PostgreSQL or local 1.696 tables. These covered guild transactions, timed scroll persistence and cancellation, duplicate sock checkout, mercenary references and withdrawal data.
- Three Python routing tests passed. Run `python tools/check_request_routes.py` from the server root for the current list.

## Stale union tab

Claude reported that a guild leaving its union still sees the old union until reopening the window. The extended two-member regression in `chat/guild_tests.rs` confirms both members receive 34B3, 3101, 34B4, the cached alliance clears and a repeat sync sends nothing. No obsolete 3102 follows. This does not establish that the open tab repaints. Keep the union tab open on both clients during a departure and compare before and after reopening. No new UI packet was inferred.
