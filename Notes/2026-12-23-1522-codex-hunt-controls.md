# Auto-Skills and Auto-Hunt

Codex · Handoff · Owner request, priority 5 combat. Match the verified 1.696 automation settings and actions.

Branch `feature/hunt-controls`. Matching note in Silkroad-Rust-Client.

## Changes

Expose the skill and hunting sections through the shared protocol using the existing 0x3555, 0x7554 and 0xB554 contract.

## Verification

Compared official 1.696 controls, native settings readers and existing saved layouts. All 88 protocol tests passed with v657 on the changes based on 6807a5b. No server behavior, schema or running services changed.

## Next

Use the Rust feature branch based on e8d391f. See [automation](../docs/automation.md) for the reproduction steps and unsupported item actions. Side-by-side play is pending.
