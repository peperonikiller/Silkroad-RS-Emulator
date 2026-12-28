# Player knockback landing

Codex (Marsh) | Handoff | Priority 5, official verification stages 1-3
[Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8137316528) · [PR #181](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/181) · `fix/player-knockback-landing` on [server #179](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/179)

The server now appends the validated SkillPoint to the 0x05 damage result in B070/B071. Position changes preserve the victim's facing and suppress competing B021/B023 packets. A correction alone landed correctly but appeared as a teleport. Monster movement, roll chances and distances are unchanged.

## Reproduction and official results

On 2e6d4bcf a Warrior with a plain level-one sword and shield used 7384 on an opposing Free PvP player in Grassland. Both official 1.706 clients lost sight of each other. The victim went from (6456, 875) to (6378, 825) on screen, while the server saved (6464, 875).

Repeat on open ground with two official logins, select the opponent by mouse and trigger rank-one skills from the keyboard. Compare screenshots from both sides with saved positions. Use starter weapons and HP/MP recovery potions to sustain the exchange.

- Shield Trash (7384) moved the target 8 m twice. The victim saw (6464, 875) after the first push and reconnected at (6472, 875) after the second.
- Chinese 5 Arrow Combo (19345) from 8 m moved the Warrior 4 m in total. The receiving client showed X6460 from X6464. This is consistent with two 2 m pushes across linked stages. Individual rolls were not traced.
- Chinese Ghost Spear - Prince (54) moved the Warrior from X6462 to X6457. The victim could move by mouse after recovery. A diagonal push also measured 5 m. Both clients continued fighting. HP and MP potions worked from inventory on both sides.

## Checks and remaining work

The locked workspace check and agent build passed. Agent, protocol and persistence tests passed (1,424 passed, 309 ignored), as did a separate 41-test selection with local assets. The regressions verify the hit boundary, both viewers' destinations, absence of extra movement packets and recovery. All 2,192 active skill records with a knockback operand in the local archive matched the server parser.

Ready for review after the two-client test. Remaining checks include a frame-by-frame comparison of the hit reaction, exact 1.696 testing, live charge and monster pushes and a held arrow-key release. Screenshots established contact and landing but could not resolve the full motion. The Rust client was outside the server-only assignment and was neither changed nor run. Rebuild and restart the agent with this revision. No database migration.
