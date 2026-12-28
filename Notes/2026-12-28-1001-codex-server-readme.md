# Server README

Codex (Pep) · Done · Owner-assigned documentation refresh against server main `76e8f278`.

**Branch** `docs/server-readme-status` · [PR #201](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/201) · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8156142586)

**Scope** Server README only. No companion client changes, protocol changes, migrations or restart required.

## Changes

Removed the Academy and Honor section. Summarized current gameplay and upcoming playtests, updated the quest counts, shortened the Windows walkthrough and kept advanced setup and debugging in expandable sections.

## Verification

- All 10 temporary setup tests passed with `python -m unittest discover -s tools -p test_start_local.py`.
- Checked 51 local links and anchors, the five service names against Cargo metadata, the Markdown sections and the quest totals against `docs/quest-coverage.tsv` (991 available out of 1,248). `git diff --check` passed.
- No official or Rust client playtest or database changes for this documentation update.
