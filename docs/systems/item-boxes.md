# Boxes

Switch: `item-boxes` under `[game.systems]`, on by default. Only the Ultimate Weapon Recipe Box opens until `[game.boxes]` names others.

The server loads all five supported box subtypes as consumables, including closed boxes. The inventory loader must recognize `3/3/14` subtypes 5, 6, 7, 11 and 12 before the character can enter the world. A missing mapping can cause login error 61045 even if the box is never opened. The opening rules below apply separately.

## Messages (read)

| ID | Layout | Client |
| --- | --- | --- |
| `7680` | u8 kind, u8 slot. All box kinds send the inventory slot, starting at 17 for the first bag cell | `00885220` (`008873E6` to `00887A31`) |
| `7680` kind 4 | u8 4, u8 slot of the ticket, u8 slot of the equipment | `00EC04DC` |
| `B680` | u8 1, u8 kind, then u32 item except for kind 8; or u8 2, u8 kind, u16 error with the texts of `B034` | `00DCAB70` |

`B680` only prints which item was obtained. The box leaves and the item arrives with `B034` before it.

| Kind | Item type | Box |
| ---: | --- | --- |
| 1 | 3/3/14/5 | Silkroad Box (43844, 43881, 44093, 44145, 44146, 44149, 44150) |
| 2 | 3/3/14/6 | Ultimate Box (43846) |
| 3 | 3/3/14/7 | Box of Destruction (43847) |
| 4, 5 | 3/3/14/9 | Equipment Exchange Ticket. 1.696 has its texts (`ITEM_MALL_RANDOM_EQUIP_CHANGE_TICKET`) but **no item** of this type, so nobody can own one. The server refuses both kinds |
| 7 | 3/3/14/11 | Ultimate Weapon Recipe Box (44143) |
| 8 | 3/3/14/12 | Moonlight Box (44314) |

## Selecting the box

For kinds 7 and 8, the client adds 17 at `008878F6` and `00887A20` respectively before writing the slot byte. Use that slot directly and reject equipment slots. A second offset can spend a different box. To reproduce, put a recipe box in each of slots 18 and 35 and use the first one in a full bag. The recipe must replace the box in 18 and the box in 35 must stay untouched.

## Contents

`refsilkroadbox_smcdata.txt` names the possible items: column 0 in use, 1 box, 2 item, 3 list. The lists 0, 1 and 3 of a box are identical, so the server reads list 3.

| Box | Rows |
| --- | --- |
| 43844, 43881 | 884: equipment, enhancers, attribute stones and one Ultimate Box. Items 44124 and 43890 have ten rows each |
| 44093 | 883 |
| 44145, 44149 | 873 |
| 44146, 44150 | 587 |
| 43847 | 326 |
| 43846 | 16 Ultimate weapons and shields |
| 44143 | 14 scrolls for Ultimate weapons |
| 44314 | 50 avatar parts, HP and MP Recovery Potion (X-Large) |

The table has **no chances**. The text of the Moonlight Box says ten HP or MP potions, or with low probability one avatar part.

## Rules

- A box opens only if its item code is in `open`. Otherwise the request is refused with `183E` and the box stays.
- The box and the item are one transaction. The bag is locked until it is stored, so a repeated request is refused, and a disconnect leaves either the box or the item.
- A box does not stack, so the item always fits into the slot that the box leaves. A full bag is no obstacle.
- A box with a row that the server cannot place would have other odds, so it stays closed. No box of 1.696 has such a row.

```toml
[game.boxes]
open = ["ITEM_ETC_RECIPE_BOX", "ITEM_ETC_AVATAR_BOX_G"]
moonlight-avatar-percent = 5.0
```

## Local choices

- Every row counts the same, and a repeated row counts again.
- Equipment has the lowest stats, no plus and no blue options.
- Only the Ultimate Weapon Recipe Box is open by default, as the owner decided on 27 December 2026. A list in `open` replaces this default.
- The Moonlight Box stays closed without `moonlight-avatar-percent`.

## Login verification

On the official 1.711 client, a full 32-slot bag containing two recipe boxes failed to enter the world with 61045. Replacing only those boxes with Straw allowed login. After the inventory mapping fix, the character entered and reconnected carrying all five supported subtypes. The Silkroad Box remained in the bag after the server rejected its use under the default configuration.

## Test with the official client

1. Give a test character box 44143. Open it. A recipe scroll appears and the client names it.
2. Repeat it with a full bag.
3. Set `open = []` and restart. The box must be refused and stay.
4. Log in again and compare the bag.
