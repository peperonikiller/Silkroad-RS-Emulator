# Login queue and secondary code
Codex (Pep) · Handoff · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8241305053)

Codex (Pep) · Owner assignment · Server only, feature/official-login-options. Check and connect full-server queue (610A/A10A, 210E) and numeric secondary login code (2116/6117/A117) to account settings. Scope silkroad-gateway, gateway protocol, tools/smc/community, tests and docs. Rust client paused. Notes/2026-12-30-2001-codex-login-queue.md

Based on d08c26b0. [CTF #272](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/272) and [roster #271](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/271) merged after 1,816 combined tests passed and 379 were ignored. Visual checks remain for the CTF clocks and doors and the roster in the official client.

## Handoff
[PR #273](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/273)

29 gateway and protocol tests passed, including temporary PostgreSQL accounts, native packet bytes and simulated agent capacity. The queue test covered a wrong secondary code, cancellation, disconnect, changed credentials and admission. All 34 community checks passed across the isolated database and restricted role runs. Edge passed enable, change and disable at 390 and 1280 pixel widths. No live deployment or native in-game walkthrough. Check the wait dialog, cancel button, automatic entry and secondary keypad on 1.696 before rollout.

Also covers 610F/A10F, docs/official-login-and-movement.md and the passcode column grant in migrations/20270101000300_website_login_code.sql. Apply grants before the site reload and gateway restart.
