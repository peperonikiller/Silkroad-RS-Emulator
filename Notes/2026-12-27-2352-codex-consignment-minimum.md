# Consignment minimum in Admin

**Done** · Codex (Pep) · Owner assignment, priority 10 · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8140764117)

Server branch fix/admin-consignment-minimum. Make the 1,000-box faction threshold visible in Game settings and verify saving and resetting. tools/smc/ui/local.* and tools/smc tests. Existing agent config, no client or packet change.

Admin → Consignment runs links to the threshold in Game settings. One whole-number field feeds the existing game.caravans.threshold key. The default button restores 1,000 and saving drops the override. The game agent reads it at startup. The next deposit checks the pooled total separately for each faction. An existing departure countdown stays intact.

Verified against dc736e8a with all 27 SMC tests and an isolated Edge session. Saved 50, reloaded, reset to 1,000 and verified the separate countdown survived. Checked required, fractional and out-of-range values, 320/375/1240 px layouts and live operator HTML, JS and CSS after a backed-up static update. Live settings unchanged. No service restart, packet, official or Rust client changes. No live trade or authenticated production save attempted.

Included in [PR #195](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/195) with the portal updates.
