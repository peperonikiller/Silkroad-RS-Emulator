# Skip pickup notices for durability-only Honor repairs

Codex · Handoff · Roadmap priority 1, stages 1–3. Stop sending a pickup for an Honor weapon when a repair changed only durability. Preserve option refreshes when a charge is spent. Builds on [server #83](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/83).

**Branch and pull request** `fix/repair-pickup-notice` · [Draft #84](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/84) · [Contributor claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8080893097)

**Matching client work** None. Server only.

**Files and packets** silkroad-agent/src/game/checkout.rs, inventory.rs, checkout_tests.rs, docs/npc-merchants.md. Repair replies 3052 and B034/06 only. No ground pickup change.

## Changes

The 1.696 client treats B034/06 as a pickup. Compare the original and repaired Honor weapon options in the checkout draft. Send just the usual 3052 durability update for the item when its options are unchanged. Preserve the existing full item update for a changed repair count. This applies to NPC repairs and portable hammers. Prices, persistence and ground pickups are unchanged.

## Verification

On 851d079 with the official 1.696 client, Balbardo repaired an unrestricted +2 Dame Blade at 7/78 for 3,179 gold. The item reached 78/78 and a gained item notice appeared despite no additional item in PostgreSQL. Repair All also showed two pickups when only one blade spent a charge.

On e16a0ef at Balbardo, a level 95 character started with 100,000 gold and four +2 Dame Blades (23388) at 7/78. The unrestricted blade in slot 37 repaired for the quoted 3,179 with no pickup notice. Away from the shop, one hammer repaired the charged blade in 36 and the unrestricted one in 39. Both showed 78/78 immediately and only the changed charge triggered a notice. The tooltip in 36 dropped from one remaining to zero. Exhausted slot 38 stayed at 7/78. A fresh launch and PostgreSQL confirmed the same four blades in the original slots, the exhausted option, two remaining hammers and 96,821 gold.

Locked workspace check passed. Agent, persistence, protocol and data suites passed 917 tests with 126 ignored. All 25 focused tests passed with local 1.696 Media and disposable PostgreSQL, including the new reply count check for both kinds of repair. Server only. No Rust client testing.

## Next

Merge [server #83](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/83) first, then retarget to main and restart the updated agent. No migration or client change. 1.696 still shows a pickup notice for a spent charge because the full update refreshes its tooltip. A silent alternative for changed options remains unverified.
