# Keep observer messages within the lifetime of their references

Codex (Sky) · Done · Phase 1 · [Board claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8246328126)

Server only, based on be7a7770. A new server build is required. No migration or client change.

## Reproduced server ordering

- A missing actor component or failed group serialization leaves a viewer without the spawn. Suppress follow-up status and appearance, queued observer changes and deferred movement for that reference. Do not send a despawn for it. Scorn must wait for an announced rogue.
- A splash or release can be collected before the target leaves and delivered after the despawn. Track IDs removed for that viewer through distribution in the same frame. Suppress an unavailable primary target and omit unavailable secondary hits. This affects presentation only.
- A successful alliance write can settle after character loading begins but before the old sheet is forgotten. Require Finished as well as a matching old roster before notifying. This follows up #295, which merged during verification.

## Review boundaries

Addresses identify known 1.696 handlers from the prior packet review. A reproduced server sequence establishes delivery order. It does not prove that the client crashes on each message.

| Messages and addresses | Server path and disposition |
|---|---|
| 3057 00DD4E00, B402 00DCC580 | game/visibility.rs now filters follow-ups when the group skipped that actor. |
| 3038 00DD79F0, 3039 00DD7F10 | sync/system.rs checks both view membership and announcement before forwarding equipment updates. Prior client observation at 00A0C8AC. |
| B070 00DCF190, B071 00DCFF70 | game/stealth.rs filters queued observer targets. A death alone leaves a visible corpse. Only a visibility change retires its ID. No cross-frame history is inferred. |
| B0BD 00DCDA90 | sync/system.rs retains its token deduplication. The deferred Scorn path at 00DCDCA9 now also waits for announcement. |
| 38F5/12 00DBAD25 | chat/guild_extras/mod.rs now gates departure during loading. Character data can clear the map at 009F7AF3. |
| B021 00DCC870, 30BF 00DDA3E0, 3207 00DB8710 | Existing FinishLoading gate, monster motion catch-up and disguise refresh. Recovery is excluded in sync/system.rs. No new failing sequence found for those gates. |
| 30C9 00DD3CD0 | Companion show path checks owner and observer readiness. No additional ordering failure established. |
| 3C82 00E00090 | game/academy/publish.rs checks readiness and membership and clears before farewell. No additional failing order established. |
| 34B5 009DC90A | Area cleanup belongs to feature/job-equipment. No leave_world or recovery changes here. |

The asynchronous page response in game/item_chest.rs can race window closure. No verified invalid item reference or crash, so no change. This review covered the server paths above and existing client evidence. It is not an exhaustive audit of client memory safety.

## Official client checks still pending

With two observers, start a multi-target cast while one target crosses the visibility boundary. Check that the remaining hits play, then re-enter and verify updates resume. Reveal a rogue with Scorn during loading and verify a single icon. With three allied guilds, send one member through a portal while another expels a guild. Check that stationary members see the notice and that the traveler gets the correct refreshed roster. Repeat with a denied expulsion and expect no notice.

## Verification

On be7a7770 with this change, cargo check --workspace --locked passed. The locked agent, persistence and protocol library and binary suites passed 1,874 default tests. The two guild database tests passed on a disposable fixture. All 21 selected ignored tests for stealth and the observer dash passed using the 1.696 archives. No gameplay session was started.

[PR #297](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/297) merged at b02b6325. Claude reported 2,464 passing tests and twelve passing scenarios with #299. This result covers the server suite. It does not establish live client behavior.
