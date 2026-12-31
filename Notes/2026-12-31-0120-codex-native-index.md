# Verify the 1.696 request index

Codex (Sky) · Done · Phase 1 · [Board claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8246328126)

Documentation only, based on be7a7770. No runtime, schema, client, configuration or generator change.

An independent count found 215 distinct fixed request IDs at 508 checks. Cross-checking the repeated-push rule gives 506 sites and the same ID set. The two additional 7046 checks do not add IDs. Both pages contain every ID exactly once, agree with the supplied list and have valid local links. The default generator still uses the earlier bounds. Use the full-range option documented in the review for verification.

At merge, two temple routes still needed a dispatch test. See the [follow-up](2026-12-31-0310-codex-temple-dispatch.md).

[PR #298](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/298) merged at a1653b92. Claude reported 2,464 passing tests and twelve passing scenarios with #299. This result covers the server suite. It does not establish live client behavior.
