# Merchant withdrawal and subsequent NPC services

Reed (Marsh) · Handoff · Phase 1 · Merchant mastery fee and subsequent NPC interaction · Stages 1–3 · Server only · `test/merchant-mastery-fee` · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8245798886)

[PR #300](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/300) · [Roadmap result](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/1#issuecomment-8248179215)

## Verification

The potion merchant opened skill withdrawal without completing the NPC request. On the local official 1.711 client the first withdrawal succeeded, but the next merchant and storage selections stopped reaching the server even after reconnect. Echoing the request option `0A` restored service after login but still left the NPC selected when closing the window.

Send one `B046` dialogue acknowledgement (`01 02`) before the existing `3204` window. The client uses the active service to decide whether to send `704B` on close. Keep the refusal path and duplicate-window guard intact. No fee or refund rules changed.

### Local verification

Dec 31, server based on `4979f0ed`, local PostgreSQL and the official 1.711 client with background keyboard, mouse and screenshots. At Herbalist Yangyun choose Withdrawing Skill with six Resuscitation Potions (3673), 500,000 gold and 200 SP. Lower Heuksal from 34 to 32.

| Level | Quoted and charged | Gold left | SP left | Potions left |
| --- | ---: | ---: | ---: | ---: |
| 72 | 0 | 500,000 | 344 | 4 |
| 73 | 238,000 | 262,000 | 344 | 4 |

At both levels the close button sent `704B`, withdrawal reopened immediately, Escape sent a second close and the potion shop opened without a logout. No second debit. PostgreSQL agreed after each logout. Reconnecting at 73 confirmed mastery 32, 344 SP, four potions and 262,000 gold in the client. Removed the local fixture and restored the prior agent.

Server build and workspace check passed. Agent, persistence and protocol suites passed 1,879 tests with 390 ignored by default. The packed skill withdrawal and temporary-table merchant purchase tests passed separately. Regression coverage checks reply order, duplicate suppression, reopening and refusals.

Deploy by restarting the rebuilt agent. No migration or client patch. Stock 1.696, live iSRO and nested-window cases remain unverified in the client. Rust client deferred.
