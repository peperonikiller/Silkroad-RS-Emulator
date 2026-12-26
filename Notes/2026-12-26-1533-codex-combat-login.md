# Potion discovery and stationary combat targets

Codex · Handoff · Priority 5 combat, official 1.696 local reproduction and server verification.

Local claim per owner request. Checked board #54. Branch fix/combat-login-and-hit-position, server only. Inspect game/join.rs, game/macro_settings.rs, game/damage.rs and agent/system.rs, 3555, 34C6, 704C and combat hit flags.

### Official 1.696 baseline on loopback

Level 72 Chinese glaive character on Mt. Roc, Auto-Potion enabled, HP 52% and MP 49%. Login at 4,000 HP and 1,000 MP used two HP and one MP without an inventory move. A login replay of the settings would not address the observed failure.

Reconnect with 100 of 3,712 MP, one small MP potion in bag slot 25 and matching full stacks in 26 and 27. Expect another 704C use after cooldown. On the original server the first stack disappeared. MP stayed around 1,250, with only passive regeneration and all reserves untouched. Moving slot 26 to 25 restored automatic use. The new stack showed 48 and MP rose past the threshold.

The combat path rolls knockback but leaves the victim in place. Keep stationary NPC hits consistent with that position while preserving player hit handling, critical damage, blocks, knockdown and lethal results. This first change preceded the displacement follow-up below.

### Server verification

A pickup refresh produced a zero-item notification and failed to restart MP. Removed that experiment. The revised path sends the normal zero-count B04C then a B034 whole-stack move into the emptied bag cell for a matching enabled potion rule. This intentionally changes the reserve slot. Inventory persistence tracks both final cells. No change to the saved rules, potion effects or cooldowns.

Workspace check passed. The locked agent, protocol and persistence lib/bin suites passed 1,167 tests with 208 ignored. Six selected ignored tests passed separately with 1.696 Media and isolated temporary database tables. Coverage includes item channels, shop quotes, reuse timing, learned spear skills, saved settings and saved vitals. The new request test checks receipt order, both slots, an immediate duplicate, disabled settings and a different selected item.

### Official retest and handoff

After reconnecting to the rebuilt agent with 100/3712 MP, slot 24 held one small MP potion and slot 27 held 32. Without bag input, MP reached 2741 and the macro showed 30. After disconnect the database retained 30 in slot 24 and no stack in 27. Restored the 49% X-Large selection in the official UI and verified item 15 enabled with ten stacks of 50 after disconnect. A second login to inspect the final layout and a shop purchase after exhausting every reserve remain unverified. The refill requires an existing reserve.

Sampled normal and Giant Wing Tribe combat on Mt. Roc. Skill 821 in the updated rotation has a 35% knockback roll in the media data. No jump was apparent in the samples, but the intermittent symptom has no confirmed before/after capture. Repeat extended fights with that skill and a second observer. Rust client unchanged and untested. Local agent rebuilt and restarted, no new migration. Other hosts need an agent rebuild and restart.

Owner narrowed the jump to knockback skills. Follow-up on the same branch covers monster displacement in damage.rs and action.rs using existing movement sync.

### Follow-up on monster displacement

The first change suppressed the unsupported hit animation. The follow-up moves a surviving monster once per successful damage event using the horizontal direction away from the attacker and the skill distance in field units. A wall or pursuit boundary prevents the move. Existing B023 sync shares the final position even during an attack. Test skill 821 repeatedly against a Giant with a second viewer. Expect a short push on a successful roll, then ordinary pursuit. This may look like a step. Visual confirmation of this final revision remains pending.

Final workspace check passed. Locked agent, persistence and protocol suites passed 1,169 tests, with 208 ignored. Two potion database tests passed separately. New tests cover distance at different ranges, a wall, coincident positions, multiple hits and one matching correction per viewer. Rebuild and restart the agent for this revision.
