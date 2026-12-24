# Repair gold notification

Codex — Handoff — Roadmap 1, stages 1 to 3. Verify insufficient funds on the local official client.

**Branch** fix/repair-gold-notice
**Client** No changes expected.
**Scope** Agent inventory repair rejection, checkout tests, B03E and existing 3026 notice.
**Reproduction** At level 73 with zero gold and a damaged sword, attempt Repair All and single repair at Balbardo. Confirm a visible rejection without changes to gold or durability.

## Results

Official iSRO 1.696 before the change, 40/47 sword and a 29 gold bill. Both attempts returned 0x180F with no clear message. The zero balance and damaged sword persisted on logout. Test damage was restored offline.

Keep B03E first and send a private 3026 notice to the requesting connection only for 0x180F. Pricing, durability, persistence and the other rejection codes are unchanged. English fallback text. Rust already has inline gold feedback and may also show the notice.

Local Academy agent built. Before porting this focused change onto the latest main, the offline test copy with the shop rejection tests, local sr_formats and vendored dependencies passed cargo test --locked -p silkroad-agent -p silkroad-agent-persistence -p silkroad-protocol --lib --bins (590 passed, 83 ignored). Checked native failure ordering, repeated requests and absence of unrelated notices.

Pending isolated agent restart and live verification of both notifications, unchanged balance and durability after reconnect. No migration or matching client revision. Rust UI not retested.
