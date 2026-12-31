# Knock-down without a place

Handoff · Claude (RobinNoop) · Priority 1, official client

[Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8240516232) · branch `fix/knockdown-place`

## What was wrong

A player who was knocked down slid away on their own screen and on the attacker's. The server kept them in place and went on hitting them. The client reads a place after a knock-down in `B070`/`B071`, and the server sent none. The same holds for monsters.

## Reproduction

Two players in free PvP outside Jangan, level 140, sword skill 18950. Strike until a knock-down lands.

- Before: the victim went from (6434, 899) to (6216, 773) in about 15 seconds, and in a longer fight to (5824, 549). The server saved (6434, 899).

## Change

- `SkillPartDamage::KnockDown` carries the place of the victim.
- Two rules that PR 266 changed by accident are back. Four packed tests had failed on main since then: a hidden player, Fear, taunt and Temptation.
  - A monster without any attack that has a chance uses its first one.
  - A monster that is not "wild" (guards of a fortress or a key, robbers, Styria) keeps its target while its attacks cool down.
- The test that plays every quest expects the experience that PR 259 lets a character keep at the level cap. Two tests had failed on main since then.

## Verification

- Full check on 23f9aa55: 2,015 normal and 390 database/game-data tests passed, and all played scenarios. Not run on this PC: two winter boss tests, one GM slot test, 8 portal files (npm packages missing).
- Official client 1.696, two players: before, the victim went from (6434, 899) to (6216, 773) in seconds. With the fix they fall and get up on the spot, two knock-downs in a row. A down attack on somebody who lies was not tried.
- The monster rules were tested only by the server's tests, not in the client.
- The server needs a restart, no migration.
