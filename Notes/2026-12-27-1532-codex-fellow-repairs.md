# Repair-invalid Fellow equipment

Codex (Marsh) · In progress · Priority 1, stages 1–3. Compare smith repairs on worn Fellow gear and bagged gear.

**Branch and pull request** `fix/fellow-repair-invalid` · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8130983031)

**Matching work in the other repository** None. Server only.

**Files and packets** `silkroad-agent/src/game/companions/fellow/{gear,tests}.rs`, `docs/systems/fellow-pets.md`, `7547/B547`.

## Verification

Compare a damaged charm with and without Repair invalid at a smith. Check the wallet, durability and reconnect in official 1.696 and local PostgreSQL. Rust client outside scope.
