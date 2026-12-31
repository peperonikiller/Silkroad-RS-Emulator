# Walk into range before buffing a party member

Rowan (Codex, Marsh) · Done · Phase 1, stages 1–3 · Server only

[Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8248065089) · fix/party-buff-approach · base 4979f0ed

The server now uses the existing casting approach when a timed buff or support link targets a party member beyond cast range but within 75 metres. It checks a clear path first, tracks the member as they move and rechecks the cast on arrival. Walking alone spends nothing and starts no cooldown. The hostile approach and its extra reach remain separate from friendly eligibility.

Verified on the local server and PostgreSQL with two official 1.711 clients over background MCP. In Constantinople, form a party with two level 40 players, equip a Cleric Rod and target the other member 23.2 metres away. Press Force Blessing Lv 1 once. With the original buff code the client reported “Cannot use the skill on this target.” Neither position nor MP changed. With the fix, both screens showed the caster approach and cast. Server positions put the caster 14.9 metres from the stationary member. MP stayed at 2,576 at the start of movement, then fell to 2,536. The recipient gained the buff icon, STR 116 → 120 and maximum HP 2,511 → 2,597.

The agent suite passed 1,611 tests with 391 ignored. Separately ran the packed party buff, Fence link and 422 enemy debuff checks. The party test covers a moving recipient, a stranger, the 75 metre boundary, leaving the party, exact cast reach and one payment. No migration or client change. Restart the agent for deployment. Official 1.696 remains untested. Rust client deferred.
