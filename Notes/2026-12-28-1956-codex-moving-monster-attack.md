# Attacks against moving monsters

Codex (Marsh) · In progress · Priority 5 combat, stages 1–3. Investigate cancelled player attacks when a monster moves during preparation.

**Branch and pull request** `fix/moving-monster-attack` · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8171072984)

**Matching work in the other repository** None. Server only.

**Files and packets** `silkroad-agent/src/agent/{system,tests}.rs`, combat documentation, 7074/B070/B071/B074.

## Changes

Trace the attack goal through preparation, release and recovery. Preserve valid range checks and newer player input.

## Verification

Pending local server and official 1.696 checks. Rust client outside scope.

## Next

Reproduce against a moving target and check interruption, costs and target switches.
