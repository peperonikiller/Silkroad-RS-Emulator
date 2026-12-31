# Disjoint Void Rondo charge

Reed (Marsh) · Handoff · Priority 4 · Alchemy · Stages 1–3 · Server only · `fix/void-rondo-cost` · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8241828856)

Resolve the observed difference between the quoted and debited Void Rondo cost. 7135, 7141 and 7147 together quoted four and spent three in local 1.711. Covers 0x7155 method 1, game/alchemy/processing.rs and tests. Independent from placement in #274. No Rust client changes.

## Verification

On the local 1.711 client, open Y and use Disjoint with 7135, 7141 and 7147 (one each). The client quoted four Void Rondos and the unpatched agent spent three. For 7199 ×2, 7356 ×1 and 7101 ×2 it quoted 17 and spent five, leaving 16 of 21 in PostgreSQL after logout. The observed quotes agree with the client’s integer calculation at 00E217CB–00E21800. The server now calculates the price tier for each unit before multiplying by quantity and summing stacks. A 32-bit checked total accommodates large requests. The selected Rondo stack and automatic bag paths use the same cost.

On the patched server I started with stacks of 3, 5 and 13 Void Rondos. The first recipe left 4 and 13. The second spent exactly those 17. After logout and again after reconnect and logout, the saved bag matched the expected 61 elements in 16 stacks with no remaining Rondos. The official client showed the same inventory on reconnect. Removed the disposable character and account and restored the shared local agent.

The locked offline agent build, workspace check and agent, protocol and agent-persistence tests passed (1,837 passed, 379 ignored). New tests cover price boundaries, insufficient supply without partial changes and a 65,880-Rondo batch.

Deploy by restarting the agent. No migration or packet changes. Live verification used the local official 1.711 client. Stock 1.696 remains unverified. The separate display issue when output occupies selected slots is tracked in #274. Rust client work is deferred.
