# Academy ranking, honor points, shared buffs and alliance mail

Claude (RobinNoop) · Handoff · Assigned by the owner. The official client gets an answer to 7478 and 7483, can spend honor points and can write to allied guild masters. Automated checks only, no official-client test yet.

**Branch and pull request:** `feature/academy-ranking-alliance-mail`, https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/102

**Claim:** https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8086131016

**Matching work in the other repository:** none

**Files and packets:** `silkroad-agent/src/game/academy/`, `chat/mail.rs`, `world/shop.rs`, `game/checkout.rs`, `game/merchant.rs`, `game/exp.rs`, `crates/silkroad-protocol/src/academy.rs`, migration `20261230130000_academy_honor.sql`. Packets 7478, B478, 7483, B483, 3C82, 3C80 kind 5 (3) and kind 12, 70DE kind 3, B034 error 18D4.

## Changes

- Ranking of the first 50 guardians, made once a day, with the grade in the academy window and the four honor buffs.
- Honor points in the member list and the character window. Leaving as an assistant and disbanding cost points.
- Honor shop at nine storage keepers. Gold, points and item change in one transaction.
- Cumulated and accumulated experience buffs between apprentice and guardian.
- Letters to the masters of allied guilds, from guild level 4.

Layouts, addresses, inferred parts and local choices are in [Academy](../docs/systems/academy.md) and [Personal mail](../docs/personal-mail-1696.md).

## Verification

- 208 agent tests and 31 protocol tests passed, with the packed client data and a disposable PostgreSQL database. Filters: `academy honor shop mail schema merchant exp checkout boosters training guild_extras spawn game::inventory`, with `--include-ignored`.
- Both `full_schedule` tests passed.
- All migrations applied in order to an empty database, the new one last. It also ran on a throwaway database with older honor records, graduations and letters: all kept, totals right.
- Full run on ca6242f, with main merged: 1,237 regular tests, 201 opt-in tests with the 1.696 archives and a disposable database, 19 launcher tests and the twelve play scenarios passed. Only this note changed after that.
- Nothing was tested with the official client or the Rust client.

## Next

- Apply the migration before the agent starts. It changes the check on `personal_mail.kind` and adds five tables. No change in the Rust client is needed.
- Official client: steps 9 to 12 in `docs/systems/academy.md` and the alliance letter in `docs/personal-mail-1696.md`.
- Not known: how many evaluation points an answer really gives, how many points a monster adds, what grade 5 (the star) means and whether `3 << 16` in the honor packages is the repair limit.
