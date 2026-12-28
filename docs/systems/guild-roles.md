# Guild roles

Switch: `guild-roles` under `[game.systems]`, on by default. It needs the switch `guild-extras`. While it is off, the request is ignored without a reply and all roles are hidden. Migration `20261229000014_guild_roles.sql`.

A guild master gives members one of the roles that the client calls fortress positions. All members see them in the guild window. Checked by the [social phase](../stress-test.md) of the stress test. Not tested with the official client yet.

## Messages

| ID | Direction | Layout | Evidence | Client address |
| --- | --- | --- | --- | --- |
| `70FF` | Request | u32 member, u8 role | Read | `00D3C070` |
| `B0FF` | Reply | `1`, u32, u32 member, u8 role, or `2` and u16 error | Read. The client does not use the first number. The server sends the guild | `00DE37F0` |
| `3103` | Push | u32, text character name, u8 role | Read. The client does not use the number. The server sends the guild | `00DE3FD0` |
| `3101` | Push | The role is in each member of the roster | Read | `00721230` |
| `30FF`, spawn of a character | Push | The role is in the guild part | Read. Both hand the byte to `00A12BB0` | `00DB69E0`, `00A114E0` |

| Role | Client name | How many | Needs a fortress |
| --- | --- | --- | --- |
| 0 | none | | |
| 1 | Commander | 1 | no |
| 2 | Deputy commander | 4 | no |
| 4 | Battle manager | 1 | yes |
| 8 | Production manager | 1 | yes |
| 10h | Training manager | 1 | yes |
| 20h | Engineer | 3 | no |

## Rules

- Only the guild master can give or take a role, also from a member who is offline. The transaction checks rank, membership, the present role and the number of holders.
- The master has no stored role (`4C58`), but every client gets role 1, the commander, for them. The client looks only at the role of the own row in the roster when it offers the items of the war, the orders at the manager and the upgrades (`00C81A90`, `00B0E4D3`, `00D1DB84`), and its text about the deputy calls the commander the guild master. While the switch is off, the master gets no role either, so the client locks these things. Whoever becomes master loses theirs, whether by a transfer, a vote or a deleted character. A trigger in the database does this.
- A member with a role must lose it before getting another one (`4C5A`). Taking away a role that nobody has gives `4C5C`, a full role `4C59`.
- Battle, production and training managers need an owned fortress (`4C5B`). The server looks in `local_fortress`, see [fortress-war.md](fortress-war.md).
- Leaving the guild removes the role with the membership.

## Local choices

- A guild that loses its fortress keeps the managers it has. It cannot name new ones.
- A role gives no power. What the roles may do belongs to the fortress war.
- `4C5D`, not during a fortress war, is not used because there is none.

## Test with the official client

1. Make a member commander. All members must see it at once and after a new login. Try a second commander.
2. Give the same member another role, then take the first one away and try again.
3. Try to make somebody battle manager. The client must say that the guild owns no fortress. Do it again with a guild that owns one. It must work.
4. Give the leadership to the commander. The new master must be shown as commander, the old one without a role.
