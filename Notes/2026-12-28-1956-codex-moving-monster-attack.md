# One cast against a moving monster

Codex (Marsh) · Handoff · Priority 5 combat, stages 1–3. Owner-reported interruption of a ranged skill when a monster moves during preparation.

**Branch and pull request** `fix/moving-monster-attack` · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8171072984) · [Draft #213](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/213)

**Matching work in the other repository** None. Server only.

**Files and packets** `silkroad-agent/src/agent/{goal,system,tests}.rs`, [skill notes](../docs/skill-parity.md), 7074/B070/B071/B074.

## Changes

Keep an acknowledged manual skill until payment. If the previous swing delays the start, approach again before the first draw and respect a replacement command. After the draw starts, finish the same cast against a still-visible monster that moves beyond reach. Keep the normal checks for town, map copy, death, weapon, costs and target eligibility. No changes to PvP range or the client.

## Verification

- Official local client 1.706 on main at 539bbe0e, existing database. With a level 45 glaive character at North-Tiger Mt., select a level 18 White Tiger and press the hotkey for rank one Flying Dragon once near maximum range. The server began an 835 ms draw, sent InvalidDistance and cancelled the release. The client displayed “Cannot use the skill on this target.”
- An initial retry closed the first draw and played a second animation. The owner confirmed the duplicate wind-up, so the final approach keeps the original instance.
- After reconnecting with the revised agent, seven Flying Dragon commands produced seven wind-ups and seven matching releases. In the last cast, the monster moved to 192.95 units during the draw, beyond the old limit of 188. The original cast dealt 590 damage without an interruption or second wind-up.
- The locked offline workspace check passed. Agent, protocol and agent persistence library and binary tests passed (1,708 passed, 350 ignored). Four new tests cover moving before and during the draw, invalid destinations, stop and retarget. The crossing test moves the monster from 182 to 205 and checks for one acknowledgement, one wind-up, one hit with the original instance and a single 219 MP cost.
- No separate 1.696, Rust client or second observer run. The local database also reported a permission warning for the unrelated Silk online-time function.

## Next

Rebuild and restart the agent to deploy. No migration or client change is required. Check the same timing on 1.696 and from a second observer if available. The release rule is based on local testing. Official live-server behavior remains unverified.
