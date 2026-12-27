# Balloon event

Switch: `balloon-event` under `[game.systems]`, on by default. While it is off, the request is ignored without a reply, a balloon in the bag is refused like any other unknown item and the Carnival Manager has no event text.

A player gets a balloon from the Carnival Manager, summons it in town and pumps it up. Each pump can raise the level or burst the balloon. "Tack" ends it early for the gift of the present level. The event runs all day by default until the [Seasonal Event Manager](seasonal-events.md#balloon-carnival) sets a one-time window. It needs the migration `20261229000017_event_claims.sql`. The official 1.696 dialogue in Jangan described the :50 giveaway and rubber exchange.

## Rubber Pieces

The 1.696 catalog identifies Rubber Piece (36260, `ITEM_ETC_E101216_RUBBER`) as a quest item of type 3.3.9.0. Pick it up by hand. Jooa counts the pieces in the backpack, so a Carnival drop needs no active journal entry. Normal loot ownership and party allocation still apply. A drop with a quest ID still follows the quest journal. The pet bag, personal storage and sale restrictions for quest items remain in effect.

## Messages

"Read" means that the layout was read completely from the client function at the given address. All numbers are little endian.

| ID | Direction | Layout | Evidence | Client address |
| --- | --- | --- | --- | --- |
| `7574` | Request | u8: 1 pump, 2 tack | Read | `00D3E8A0`, called from `00768380` |
| `B574` | Reply | u8 1 for a pump, then u16 1, u8 level and, only at level 6, u8 points. Or u16 2 and u16 code: `B004` no room in the bag, `B005` burst with u8 level | Read | `00DFAF10` |
| `B574` | Reply | u8 2 for a tack, then u16 1, or u16 2 and u16 `B004` | Read | `00DFAF10` |
| `3573` | Push | u8 1 started. 2 ended. 3 and u32 best score. 4, u32 best and u32 own score | Read | `00DFB470` |
| `357C` | Push | u8 1 and u32 item for the own balloon. u8 2, u32 player, u32 item for another one | Read | `00DFB7E0` |
| `357E` | Push | u32 player, u32 item, u8 level. Level 0 removes the balloon | Read | `00DFB8F0` |
| `704C`, `B04C` | Both | An ordinary item use. The type is the packed word of the item. Its low four bits are flags, for example of cash items. The server compares only the type and answers with the whole word. Errors: `1905` wrong place, `1906` a pet is out, `190B` not now | Read | `00CDE110` |
| `3013` | Push | Bit 4 of the event mask is set when the event is planned | Read | `00925220` |

## Rules

- The Carnival Manager `NPC_CH_EVENT_CLOWN_BALLOON` stands in seven towns. From :50 to the next hour during the event, each character can claim a pair once while stock lasts. Each balloon is independently drawn from Big Potion, UFO, Treasure Box and Rainbow. The other choice exchanges all complete groups of ten Rubber Pieces for Unicorn balloons and leaves the remainder. A full bag must not spend stock or rubber. The texts for this come from the client's data. No code of the client uses them, so the server sends them as a conversation.
- A balloon can only be summoned while the event is open, in Jangan or Constantinople (`eventfestivaldata.txt`), without a pet or transport in the world, and once at a time.
- The server rolls each pump. The balloon item stays in the bag until the balloon ends. Then the item, the gift, the bag space and the count of the day are one transaction. The answer follows after the commit.
- A repeated click before the answer changes nothing. A click while the bag is locked waits.
- A burst uses the selected item, rolls a level 1 reward and counts for the day. Each result is saved with the spent item and count. A second identical balloon in another slot is untouched.
- Level 6 ends the balloon with its gift and the points. After the reply to the pump the server also sends the reply to a tack, because the client keeps the window and the model until then (`00DFAF10`, `00768F40`, `009D95E0`).
- Logout, a crash, a teleport and a return to town end the balloon. Its level is lost, the item stays and nothing is counted. Death does not end it.
- Each button needs the item in the bag. If it was put away, the balloon ends without a gift.
- A balloon that is out when the event closes can be finished.
- Players around see the balloon and its level. They lose the model when it ends.
- A count belongs to the day or the opening of the server's clock. If the clock is set back, no new count begins until the stored day is over.

## Configuration

`[game.events.balloon]` in `configs/agent_server.toml`. Every value is optional. An example is in `config-templates/agent_server.toml`.

| Key | Default |
| --- | --- |
| `schedule` | All day, local server time. The free giveaway only runs from :50 to the hour |
| `hourly-claims` | 100 pairs per server per giveaway |
| `rubber-chance` | 0.10 per qualifying monster kill |
| `level-gap` | 9 levels above or below the killer, inclusive |
| `season` | 1. Change to a new number for a fresh scoreboard |
| `daily-limit` | 10 finished balloons per character |
| `chances` | 0.9, 0.8, 0.7, 0.6, 0.5 for the step to level 2, 3, 4, 5 and 6 |
| `points` | 10 for Rainbow at level 6. Unicorn, Big Potion, UFO and Treasure Box earn 2, 4, 6 and 8 respectively |
| `rewards` | One list for each level: 1,000 gold at level 1, up to 40,000 gold, 20 potions or 3 return scrolls at level 6 |

An empty schedule closes the event. A wrong item code, amount or chance stops the start.

## Local choices

- All chances, gifts, points and limits.
- The daily limit governs starting balloons independently of claiming or exchanging them.
- Scores persist by season in character_event_claims. The panel shows personal and best scores. No end-of-season payout is configured.
- If the storage refuses the change or the item is gone, the client gets the text for a full bag, because no other text closes the window safely.

## Unknown

- Whether the level in a burst reply is the last level or the one that was tried. The server sends the last one.
- How the client shows its own balloon when `357E` names it. The server never sends that.

## Test with the official client

1. Apply the migration and restart the agent. Go to the Carnival Manager in Jangan at :49, then again at :50.
2. Check that the first attempt at :49 is refused. Claim two at :50. A repeat claim must fail. Reconnect and verify both items.
3. Use the balloon in the bag. The window opens. Pump it and compare the level with a second client next to you.
4. End one balloon with "Tack". Check the gift, log out and return.
5. Let one burst. Only that balloon disappears. Check the level 1 reward and the remaining inventory after reconnecting.
6. Summon one, pump it once and teleport. The item must still be in the bag.
7. Try to summon one in Hotan, with a pet out and while berserk. Each attempt must be refused.
8. At :00 check that the free option is refused but exchanging 21 pieces still yields two Unicorn balloons and one leftover piece.
