# Monster support and cooldowns

**Handoff** · Codex (court) · Owner-directed server phase 1 stages 2–3 · `fix/monster-support-cooldowns` · Monster self and ally buffs, healing and per-skill reuse. Scope game/attack.rs, game/monster*, agent/goal.rs, agent/system.rs, skilldata.rs, targeted tests and docs/systems/monster-skills.md. No patrol or friends changes, no clients or services.

[Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8238999521) · Base b49031aa · [Draft PR #266](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/266) · Implementation e3e61412. Official verification pending.

## Handoff

The existing parser already exposes the required timing, target and effect fields. No skilldata.rs edit was needed. The changes are confined to combat selection, release, tests and documentation. No migration, switch or matching client change. Use a rebuilt agent when gameplay testing is authorized. No deployment, running service access or client control here.

The locked offline workspace check passed with warnings. The agent suite passed 1,546 tests and skipped 375. The data suite passed 30 and skipped one. The separate read-only 1.696 Media.pk2 test passed and confirmed 74 self-only buffs, 28 ally-capable buffs and 15 direct heals.

Reproduce with `cargo test --locked --offline -p silkroad-agent -p silkroad-data --lib --bins` and, with SILKROAD_MEDIA_PK2 pointing to local media, `cargo test --locked --offline -p silkroad-agent packed_monster_support_and_long_reuse -- --ignored`.

## Official 1.696 checks still pending

- Fight Ivy 14778 near a second player. Look for 10522 on Ivy alone and removal after 60 seconds.
- Injure monsters near Snake Woman 14809. Check 10618 healing, 10619 strengthening and the 100-unit boundary. The player should not receive either effect.
- Retarget White Snake 14839 between players. Compare successive 10724 starts on one spawn. Expect ten seconds or longer, with other attacks continuing.
- Compare the same reference at ordinary and giant rarity. Check a late observer for buff icons and removal.

[Data, local choices and unresolved details](../docs/systems/monster-skills.md) include ally selection, animation timing, group-zero replacement and the unknown mscc field. No health threshold was assumed. Confirm those choices before calling the behavior official.
