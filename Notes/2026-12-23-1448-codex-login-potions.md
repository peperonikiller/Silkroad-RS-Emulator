# HTTPS sign-in and shared potion cooldowns

Codex · Handoff · Owner request and priority 5. Protect Rust passwords in transit and use the initiating potion's cooldown for its group.

**Branch and review** `fix/secure-login-and-potion-cooldowns` https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/15

**Matching work** https://github.com/peperonikiller/Silkroad-Rust-Client/pull/13. The Rust client at `f03820c` requires server `1addbee` or later.

**Files and packets** Launcher service, gateway, both protocol crates, item data and agent inventory. Login 610A, reservation 6103, status 3057 and item use B04C. README and roadmap updated.

## Changes

Relay HTTPS login to the loopback gateway and return only its single-use reservation. Enforce per-link recovery deadlines and snapshot status modifiers on successful use.

## Verification

- The server workspace check and 255 enabled tests passed. The client all-targets check and 271 enabled tests passed. Optional database, asset and gameplay tests are separate.
- Rust reached character selection through both the local gateway and the certificate-verified loopback HTTPS proxy. Invalid test credentials returned 401 with no body. No world entry.
- The official client keeps its existing login path. The owner confirmed recovery amounts in both clients. A new official login and the complete live cooldown timing comparison are still pending.

## Next

Deploy the launcher service and allow POST /v1/login over HTTPS before rolling out the client. No new database migration. On the play host the service is active and the agent already includes the cooldown changes. Gateway log redaction takes effect on its next rebuild and restart.

Verify a fresh installation from another computer. Compare a grain followed by a potion of the same group with MP and Vigor still available. Repeat with Panic and Combustion. See the [cooldown test plan](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/main/docs/auto-potion.md#recovery-item-cooldowns).
