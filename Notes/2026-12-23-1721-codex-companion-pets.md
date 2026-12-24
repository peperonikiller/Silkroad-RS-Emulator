# Pickup and attack pets

Codex · Handoff · Owner request · Priority 3 companions

Branch `feat/pickup-attack-pets` from `653228c`. The owner reproduced silent right-clicks in 1.696. The old server excluded these summon items. The old logs do not establish which requests arrived. Static review identified the owner and world messages and dismiss command. See the [implementation and live check](../docs/companion-pets.md).

The agent accepts unused Monkey and Grey Wolf scrolls with `riding-horses` enabled. It validates ownership, follows players, collects eligible loot, attributes wolf attacks and dismisses companions. No schema changes. Restart only the idle agent with the matching binary. Leave active sessions untouched.

Verified the default agent check and the agent build with riding and exchange enabled. Passed 89 protocol tests, 133 agent tests and three additional local pack checks covering unused items, riding and companion models, loot restrictions, skill data and ownership. Rust stream, model loading, motion and attack playback passed in the paired client branch `fix/personal-storage-controls`.

Still pending live verification of both summons, client UI and dismissal, shared visibility, pickup and wolf attacks on 1.696 and Rust. The implementation is limited to these two models and session behavior.
