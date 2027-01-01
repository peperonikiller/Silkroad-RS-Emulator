# Item and skill extras

Switch: `item-extras` under `[game.systems]`, on by default. While it is off, the requests on this page are ignored without a reply.

It lets a player take back skill ranks and mastery levels with a skill restoration potion, or with the quest potion at a potion merchant. The [Berserk appearance scrolls](#berserk-appearance-scrolls) use the separate timed scroll system.

## Messages

"Read" means that the layout was read completely from the client function at the given address. All numbers are little endian.

| ID | Direction | Layout | Evidence | Client address |
| --- | --- | --- | --- | --- |
| `7046` | Request | u32 NPC, option `0A`. The menu entry "Withdrawing Skill" | Read | `00D2B060` case `16` |
| `B046` | Reply | Success is `01 02` for the NPC dialogue. Failure is `02` and a u16 error. | The client records the service for the close handler. | `00DBF370`, `0085ADF0` |
| `3204` | Push | Empty. Opens the window for potion `3673`. The client aborts if the window is open already. | Read | `00DCBC30` |
| `7202` | Request | u32 potion item, u32 skill (the rank known now), u8 rank to keep | Read | `00D481D0` |
| `B202` | Reply | `1` and u32 skill, or `2` and u16 error. The rank known now means "forgotten", any other ID is the rank that remains | Read | `00DCBAC0` |
| `7203` | Request | u32 potion item, u32 mastery, u8 level to keep | Read | `00D42DE0` |
| `B203` | Reply | `1`, u32 mastery, u8 level, or `2` and u16 error. The client aborts if it does not have the mastery | Read | `00DCB890` |

The error texts are in `00CDDF20`: `7801` not learned, `7802` invalid level, `7803` unknown, `7804` not enough gold, `7805` not enough potions, `7806` needed by another skill.

## Rules

- The player uses item `3828`, `9236`, `24440`, `35257`, `41619` or `43678` from the bag (`texttooltipdata.txt` lists them for this window). The client opens the window by itself (`00C91760`). No request reaches the server at that moment.
- One potion pays for one rank or one mastery level. The client window shows the same count and a refund of 100 percent.
- A skill gives back the skill points of every removed rank from the game data. A mastery gives back what its removed levels cost. Learning uses the same tables.
- Potion merchants show "Withdrawing Skill". With potion `3673` in the bag the server acknowledges the NPC dialogue with `B046` before `3204` opens the window. Without that potion, or while the window may still be open, the server sends only the failure reply.
- Potion `3673` gives back 80 percent. The lost points are the total times 20 divided by 100, rounded down. It works only near a potion merchant.
- From level 73 on, potion `3673` also costs gold. The formula is below.
- A mastery cannot go below the level that a known skill needs. A skill cannot go below the rank that another known skill needs.
- Refused: a rank that is not the current one, a level that is not lower, a dead, casting, returning or loading player, a locked bag, and a second request while the first is being stored.
- Potions, skill or mastery, and skill points are one transaction. The player sees the result after the commit. While it runs, learning is refused, and saves leave the masteries out and only add skill points that were gained meanwhile, so that a logout cannot store the old values over the new ones. If the server does not learn the result of the commit, the player is disconnected and loads the stored state.

## Berserk refills

Use an eligible 3/3/1/8 potion from the bag with `704C`. The agent checks the actual item, level, cooldown and player state. It consumes one dose and fills an incomplete gauge to five in one transaction. Only after commit does the owner receive `B04C` with the remaining stack and `304E` with five points and source 0. With a source the client keeps the points at that object until it dies (`00DDAC30`, `009E1400`), so the gauge stayed dark while the player's own ID was sent. The empty gauge after activation goes out the same way. Activation still uses the ordinary Berserk action.

The 1.696 definitions covered here are 23274, 23441, 24336, 24778, 32897, 40377, 40378 and 41617. This excludes the quest and mall items of the same subtype. Energy of Life (3/3/13/14) is a separate item. The GNGWC and E080723 tooltips describe a full refill and exclude active Berserk.

Local choices pending live tests include refusing an already full gauge, identifying the player as the source of the points, and reading a positive second parameter as milliseconds (3, 10 or 20 minutes). Untimed variants use the standard one-second delay. All share one session timer. Kill rolls pause for this player while the refill is saving, including on a failed save.

On a disposable character with two doses of 24778 and two points, use one, repeat immediately, then reconnect. Expect five points and one dose, with no automatic activation. Try again during Berserk and check the dose remains. Compare official 1.696 first and Rust second. The test `berserk_refill_commits_gauge_and_stack_together` uses local Media and temporary PostgreSQL tables.

## Gold for the quest potion

Read from `00C52A40`. For each removed rank or level the client computes

`G / 0.8 * 80 * (m / 10 + 1) + 0.5`

in 64 bit floating point, drops the part after the point, and adds the results.

- `G` is the second column of `levelgold.txt` for the level of the character (`008FDFD0`, `GetDropGold`).
- For a skill, `m` is the mastery level that the removed rank needs. If the first of its two required levels is zero, the second counts. No skill in the 1.696 data has a second one. For a mastery, `m` is the removed level minus 1.
- Example: at level 80, `G` is 305. A rank that needs mastery level 8 costs 54,900 gold.

Without enough gold the reply is `7804`.

To test the fee boundary, give a character six Resuscitation Potions, 200 SP, 500,000 gold and Heuksal mastery 34 with no dependent skills. At Herbalist Yangyun choose Withdrawing Skill, then lower Heuksal to 32. Expect four potions and 344 SP. The balance should stay at 500,000 at level 72 and fall to 262,000 at level 73 with a base gold value of 280. Close the window and reopen the same service, then try the potion shop. Check the values after reconnecting in the same client process.

## Local choices

- A skill whose own effect is still running on the player cannot be taken back. The reply is `7803`.
- The merchant opens the window only when it cannot be open already. See the next section.
- The potion items `35257` and `43678` have the same type but are not among the items for which the client opens the window. They are refused.

## When the merchant may open the window

`3204` while the window exists stops the client with a failed check (`00DCBC30`). Nothing in the click on an NPC (`0087EF60`, `00861050`) or in the request for its menu (`00885120`) looks for the window, so the player can reach the entry again while it is open. This is also true for a window that a potion opened.

- The request uses menu option `0A`. The reply registers dialogue service `02`. The close handler checks for service `02` or `12` (hex) before sending `704B` (`00C56290`). Echoing `0A` instead let the window disappear locally without a close request in the 1.711 test.
- The answer `B04B` destroys the withdrawal window only if no trade window and no dialogue is shown. Otherwise `B04B` closes that one first (`00893940`).
- The server keeps the same order: trade window, dialogue, withdrawal window. After `3204` the entry is refused until a `B04B` has closed the withdrawal window. If the player opens another NPC over the window, closing that dialogue does not count.
- A potion opens the window without any request, and closing it sends none. So a player who has or had one of these potions since entering the world gets no window from the merchant until the next login. The potions themselves work as before.
- If the client refuses `3204`, because its macro window is open (`00892900`), the server still counts the window as open. The next login clears this.

On the local 1.711 client, both the close button and Escape sent `704B`. At levels 72 and 73 the same character could immediately reopen withdrawal, close it and use the potion shop. The nested-window cases above still need an official-client check.

## Berserk appearance scrolls

The 1.696 client spells these item codes `WHAN_LOOK_CHANGE`. The item type is 3/3/13/13. The first parameter must be 6 and the second must match the duration in seconds. The 1.696 text rows 9151–9156 describe the three appearances in the same order in each group. The English client calls the PANDA item Panther.

| Appearance duration | Regular item IDs | Event item IDs |
| --- | --- | --- |
| 3,600 seconds | 41201–41203 | 41322–41324 |
| 7,200 seconds | 41420–41422 | 41426–41428 |
| 10,800 seconds | 41423–41425 | 41429–41431 |

Use the item from the bag with `704C` outside Berserk mode (UI text 5551). The effect changes only the appearance during Berserk (5553). It grants no gauge, time or damage. The item debit and timed effect share one transaction. The official client asks for confirmation before replacing an active look. After confirmation a successful checkout consumes one scroll and replaces the appearance with the new scroll’s full duration. Using the same look again restarts its timer. Unused time is discarded. The new expiry survives reconnects. The owner and observers receive the old `30BF` end before the new `30BF` start. Apply migration `20270101000200_berserk_look.sql` before using the feature.

The owner and nearby observers receive `30BF` with the character ID, state `14` hex, on byte 1, item ID and remaining seconds (`00DDA3E0`). Clicking the icon of kind `15` hex sends `7619` with bytes `14 00` and the item ID. Cancellation removes only the sender’s matching appearance and checks the stored expiration to protect a newer use. Expiry or committed cancellation sends `30BF` with the same state, byte 0 and the item ID.

Claude confirmed in official 1.696 that 41201 spent one scroll and showed a timed icon that survived reconnect. During Berserk both players saw the penguin. Cancelling the icon ended the look, while the running Berserk kept its figure until it ended. The earlier server refused a second scroll despite the replacement prompt.

For retest, use 41201 outside Berserk. Decline a second use, then confirm it after the timer drops. Expect exactly one more scroll spent and a fresh hour. Repeat with a different appearance, check the observer and reconnect. Test expiry separately.

## Not built

| ID | What the client shows | What is missing |
| --- | --- | --- |
| `7160` | After confirmation (`0086632D`), `00B84580` sends one pair of u32 values for each entry before opening a stall. See below. | No known grant identifies an eligible effect. Keep refusing the request without changing inventory or buffs. |
| Item lock: `7580`, `7581`, `7583`, `3585` | A lock on an item of the bag | Nothing. The owner does not want an item lock. The layouts are below |
| `7680` | See [boxes](item-boxes.md) | Works there for the boxes that are open |
| Chat kind 18 | A party line that starts with `^`, see [party_extras.md](party_extras.md) | Who receives it. The writer gets a failure |
| `758A`, `758B`, `7591` | See [item-exchange](item-exchange.md) | `758B` and `7591` work there. For `758A` the amounts are unknown |

The client reads three u32 values A, B and C in `315C` and stores A and C keyed by C (`00DF9A90`, `00B8027D`). The stall loop sends `7160(A,C)` for every entry without checking an item or skill (`00B84631`, `00D3D526`). `315E(X,Y)` removes the entry keyed by Y (`00DF9B74`, `00B7DD5C`). `B160` reads success 1 and two u32 values or failure 2 and a u8. The reply alone does not remove the entry (`00DF94A0`).

The server never sends `315C`. A recording of a known effect grant followed by stall confirmation and removal is needed to identify A, B and C before producing these packets.

The item lock, for the record:

| ID | Layout | Client |
| --- | --- | --- |
| `7580` | u8 slot of the tool, u8 slot of the item, text code | `00D48050` |
| `B580` | `1`, u8 slot of the tool, u32 tools left, u8 slot of the item, or `2` and u16 error | `00DFD890` |
| `7581` | u8 slot | `00885220` |
| `B581` | u16 `1` and u8 slot, or u16 `2` and u16 error | `00E05C20` |
| `7583` | empty | `00F4AAB0`, `00F4C2A0` |
| `B583` | u16 `1`, or u16 `2` and u16 error. The countdown is 7200 seconds | `00DFA040` |
| `3585` | empty | `00D3E2A0` |

An item can carry the lock in group 4 of its data (`01061B20`). The server never sends it.

## Test with the official client

First of all, without any restoration potion since the login and with potion `3673`: open the window at a potion merchant, leave it open, click the merchant again and choose the entry again. The client must not abort. Then close everything, click the merchant and choose the entry. The window must open. Repeat it after a withdrawal, and with a shop opened in between.

1. Give a test character potion `3828`, a skill with several ranks and enough mastery levels.
2. Use the potion. Lower the skill by one rank, then by several. Check the points, the potions and the skill window.
3. Remove a skill completely. Check that its icon is gone and that it cannot be cast.
4. Try to lower a mastery below what a known skill needs. The client should show the text for `7806`.
5. Lower a mastery. Check health, mana and the mastery window.
6. Give the character potion `3673` and choose "Withdrawing Skill" at a potion merchant. The window should open and show 80 percent of the points. Compare its gold with the gold that is taken, below and from level 73.
7. Use potion `3828`, leave its window open and choose the entry at the merchant. It must be refused. Also try the entry without potion `3673`.
8. Log out directly after a withdrawal and return. Points, ranks and potions must be the same.

See also [avatar-options.md](avatar-options.md) for `34A9`.
