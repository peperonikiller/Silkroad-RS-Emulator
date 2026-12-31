# Knock-down without a place

In progress · Claude (RobinNoop) · Priority 1, official client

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

- Pending.
