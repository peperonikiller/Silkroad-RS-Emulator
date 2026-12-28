# Union party

Switch: `party-extras` under `[game.systems]`, on by default. No migration.

Two to four parties can form a union. All members see each other in the union window, with level and position. The leader of the party that starts it is the host.

## Messages

| ID | Direction | Layout | Evidence | Client address |
| --- | --- | --- | --- | --- |
| 7597 | Client to server | `u32 target, u8 options` | Read from the client | 00D49260 |
| 7598 | Client to server | `u32 target` | Read from the client | 00D497A0 |
| 7599 | Client to server | Empty | Read from the client | 00D49C60 |
| B597, B598, B59A | Server to client | `u8 1`, or `u8 2, u16 error` | Read from the client | 00DB8DC0, 00DBCCF0, 00DBD560 |
| 3080 | Server to client | `u8 12` (new union) or `u8 13` (existing union), `u32 inviter, u8 options` | Read from the client | See `union_party.rs` |
| 359C | Server to client | `u8 3, u32 union, u32 host party, u8 options, u8 count`, then per party `u8 2, u32 party, u32 leader, u8 settings, u8 count, members` | Read from the client | 00DCA2A0 |
| 3864 | Server to client | `u8 type`, see below | Read from the client | 00DBFC00 |

Members have the same layout as in the party list 3065.

| 3864 type | Meaning | Layout after the type |
| --- | --- | --- |
| 1F | Union closed | `u32 union, u16 reason` |
| 20 | Party joined | One party as in 359C |
| 21 | Member joined another party | `u32 union, u32 party, member` |
| 22 | Party left | `u32 union, u32 party, u16 reason` |
| 23 | Member left another party | `u32 union, u32 party, u32 member, u16 reason` |
| 25 | New host leader | `u32 union, u32 leader` |
| 27 | Level and position | `u32 union, u32 party, u32 member, u8 22, u8 level, position` |
| 28 | New party leader | `u32 union, u32 party, u32 leader` |

The client stops with an error if 23, 25 or 28 name somebody who is not in its list. The server therefore compares each union with what every client already shows. Members of a party that changed get the whole list again. A client that was loading gets 22 for its own party, which clears its list, and then a new 359C.

## Rules

From the client text:

- Only party leaders can ask, and only a party leader can be asked.
- Both parties need experience and item share.
- One Union Party Ticket is needed (`ITEM_ETC_UNION_PARTY_TICKET_GUILD` or `ITEM_ETC_UNION_PARTY_TICKET_GOLD`).
- At most four parties. A party can be in one union only.
- The host chooses how the union shares (`NIFUnionPartyWnd`, 00F75A87 and 00F760BF). Bit 1 is "Exp Auto Share", bit 2 is "Item Auto Share" and bit 8 is "Distribute items randomly". With bit 1 the experience of a kill is split among all members of the union in range. With bit 2 a shared item goes to the members of all parties in turn, with bit 8 to a random one. Without them each party shares as before.
- **Bonus of the experience.** The owner decided this, because no client text gives a number for a union. The bonus of 20 percent for each further member counts only the party of the player who dealt the damage, up to 8 members in range, and never the members of the other parties. What that party gains is then split among everybody in the union who is in range. If several parties hurt a monster, each part of the damage has the bonus of its own party.
- The union ends when the host leaves, when the host party ends or when one party is left.

## Local choices

- The ticket is taken when the other leader accepts, for a new union and for each further party. The players are linked after the database has stored it. If a party ends in that moment, the ticket is used up.
- Only the host leader can invite. The options cannot be changed later: the client has no request for it.
- Both leaders must be on the same job side, as inside a party. Otherwise the answer is the one for an invalid player.
- Range and pickup rules are those of a party: only the killer's party can pick a shared item up. Quest kills and party monsters look at the own party only.
- An invitation ends after 30 seconds. The target must be in view.
- Positions are sent once per second.
- A dead leader cannot ask, accept or leave.

## Other systems and the union

- **Reverse Return list:** the own party only. The client looks each listed member up in the list of its own party (0070D190) without a check. Union members are in another list (00709700), so naming one would stop the client.
- **Location pin:** the own party only. The client's text says that the pin is shown to party members. `3540` itself does not check anything.
- **Target support:** neither party nor union matters. It follows whoever is selected.

## Not handled

- Chat kind 18, a line that starts with `^`. The client checks that the writer is in a party (007101A0, the same check as for `#`), shows the line as "Party" in another colour, and reads sender and UTF-8 text. It may be the chat of the union party, but nothing in the client says so: it does not ask for a union, and no text names the channel. The writer gets a failure. Watching two parties of a union on an official server would settle it.
- The Rust client does not know the union types of 3864. It logs and skips such a message, and it shows no prompt for a union invitation, so its players cannot answer one.

## Test with the official client

1. Form two parties, both with experience and item share. Give one leader a ticket.
2. The leader asks the other leader for a union. Accept. One ticket is gone, and all four players see both parties in the union window.
3. Move one player. The others see the new position.
4. Let a member of the second party leave and join again. Every window follows.
5. Teleport one player and change a party meanwhile. The list is right after loading.
6. Make somebody else the leader of each party.
7. The second leader leaves the union. The window closes for everybody.
8. Repeat with the host closing the union, and with the host party being disbanded.
