# Official-client review scope

[Contributor claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8185497470) · Owner-assigned server compatibility review, stage 2.

**Handoff** · Codex (Pep) · [Server PR #221](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/221) on #225, review/official-names-221. Official protocol and server checks passed at 84ab7506 on 9ab58669 including 1,492 agent, 238 protocol, 17 persistence and isolated personal mail. Owner paused Rust client work. Defer mailbox recipient conversion until it resumes. Live official non-ASCII name checks pending.

Use the official client to check that a pet name or guild invite containing a local-code-page letter receives an answer. The tests exercise the wire input and normal failure path. No migration. Restart the agent for the typed-name changes. The review guidance itself needs no deployment.

[Review guidance PR #226](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/226) tracks the server-only instructions.
