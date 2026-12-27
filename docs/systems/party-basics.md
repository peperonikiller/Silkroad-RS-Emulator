# Parties: refusals, quests and shared loot

No switch. The union, the location pin and the Reverse Return list have pages of their own: [party extras](party_extras.md) and [party guide](party-guide.md).

## Refusals

`B060`, `B062`, `B067`, `B069`, `B06A`, `B06B`, `B06D` and `B06E` end with a u16 reason. The client looks it up in one table (`00CDCE60`). Codes 1 to 5 are read as they are, the others start at `2C`.

| Code | Text of the client | When the server sends it |
| --- | --- | --- |
| `0004` | The object is too far | The target is out of view |
| `0005` | Wrong calculation | Settings or listing data that the client itself would not send |
| `2C06` | Matching cannot be used at this moment | One of the two is busy: trading, or with another open question |
| `2C0A` | Cannot create a party at your level | An invitation to a new party below level 5 |
| `2C0C`, `2C17` | Refused | The other player declined. Creating and joining have their own code |
| `2C0F` | Cannot find target | Nobody has this number any more |
| `2C10` | No answer | 30 seconds are over |
| `2C13`, `2C14` | The party is full | 8 members with shared experience, 4 without |
| `2C18` | Belongs to another party | The invited player is in a party |
| `2C1B` | Already in a party | A second request to create one |
| `2C1C` | Cannot find the party | The listing or the party is gone |
| `2C1D` | Leader only | Inviting, or changing or deleting a listing as a member |
| `2C1E` | Not the required level | Outside of the levels of a listing, or a listing by somebody below level 5 |
| `2C1F` | In the process of joining | The applicant already applied somewhere |
| `2C23` | Job sides | Trader or hunter with thief |
| `2C25` | Has a listing | The new party would have other settings than the own listing |
| `2C2D` | Cannot submit a request | Blocked, see [block list](block_list.md) |

- Only founding needs level 5 (`SRO_MSGTIP_46`, and `00C0113A` for a listing). A guest can have any level.
- When the time is over, or the player who asked leaves, the invited player gets `B067` with `2C10`. This closes the question on the screen (`00DBCFA5`).

## Quests in a sharing party

From the tips `SRO_MSGTIP_38`, `93`, `94`, `95`, `98` and `138`. The party needs both experience and item share.

- A kill counts for every member who has the quest. The killer does not need it.
- A quest item falls at most once for each kill and quest. The members who still need it take turns. Only that member can pick it up.
- The member must be alive, in the world, and within the [party range](party-proximity.md) of the killer: 75 metres, in the same world and copy of the map. The killer always counts.
- In every other party only the killer counts, as before.

Local choice: the range is the one for shared experience. The turns are kept in memory for each party and objective.

## Shared loot

| ID | Direction | Layout | Evidence | Client address |
| --- | --- | --- | --- | --- |
| `3068` | Push | u32 member (number in the world), u32 item, then the amount: u16 for items of the second type 3, otherwise u8 | Read from the client | `00D9D790` |

- The u8 is an amount and not the plus of the item. The client stops at an assertion `wCount == 1` for any other number (`00D9D948`).
- When a shared item is picked up, by hand or by a pet, everybody else in the party who is in the world reads who got it. The recipient sees the usual pickup line.
- For gold the amount is a u32, and the client prints "[%d]gold is distributed to [%s]." (`00D9D876`). Every member reads one line for each other member who got a part.

### Gold

With item share on, the gold of a monster is divided equally: two members get 50 percent each, four get 25 percent, eight get 12.5 percent. It does not matter who picks it up, by hand or with a pet.

- A member gets a part when alive, in the world, not in the middle of a trade, and within the [party range](party-proximity.md) of 75 metres of whoever picks it up. The gold is divided among those members only.
- What cannot be divided goes to whoever picks it up. That is also everything when there are fewer coins than members.
- Without item share the gold belongs to the player who killed the monster, as before.
- Gold that a player put down is never divided.

Local choice: equal parts and the range. The owner decided that the split depends on the setting and on the number of members.

## Test with the official client

1. Two characters below level 5. One invites the other. The reason is the level. With level 5 on the inviting side it works.
2. Invite somebody and let the other side decline, then wait 30 seconds without an answer. Both reasons differ, and the question closes.
3. Fill a party without shared experience to 4 and invite a fifth.
4. Take the same hunting quest with both characters and form a party with experience and item share. Kill with one. Both count. Repeat with a quest that collects items. The items take turns.
5. Repeat it with one character far away, then dead, then in a party without item share. Only the killer counts.
6. Kill monsters until shared items fall and pick them up with one character. The other one reads who got each item.
7. Pick up gold of a monster in that party. Both characters get half, and each reads the line of the other. Repeat with the second one far away, in a party without item share, with gold that one of them dropped, and with a pickup pet.
