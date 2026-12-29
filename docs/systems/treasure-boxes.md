# Treasure boxes in the Tomb of Qin-Shi

Switch: `treasure-boxes` under `[game.systems]`, on by default. Four boxes stand on level 2 of the tomb. Without the switch they stand there and do nothing.

Boxes 2 to 4 were opened with the official client on 28 December 2026. The pages for damage, monsters and the missing key came. "Confirm" on the last page did nothing then. The client had sent `30D4` with 1, and nobody answered. Now the window closes, see [30D4](../npc-1696.md). That still has to be tried in the client.

## What the client data says

| NPC | Box | Key |
| --- | --- | --- |
| 23261 `NPC_TQ_TREASUREBOX1` | Courage Box | 22626 `ITEM_ETC_TREASUREBOX_KEY_COURAGE` |
| 23262 `NPC_TQ_TREASUREBOX2` | Trial Box | 22627 `ITEM_ETC_TREASUREBOX_KEY_TRIAL` |
| 23263 `NPC_TQ_TREASUREBOX3` | Challenge Box | 22628 `ITEM_ETC_TREASUREBOX_KEY_CHALLENGE` |
| 23264 `NPC_TQ_TREASUREBOX4` | Hero Box | 22629 `ITEM_ETC_TREASUREBOX_KEY_HERO` |

- Each stands once in region 0x8006 (`npcpos.txt`).
- The text of a key says that a box brings treasure, damage or monsters, by luck.
- The conversation has its own texts: `SN_NPC_TQ_TREASUREBOX1_BS` to `4_BS` for the greeting and `SN_TALK_QET_TQ_TREASUREBOX_01` to `_05` for "open", damage, monsters, no key and a full bag.
- The conversation uses the ordinary NPC messages (`7046`, `30D4`). Which text belongs to which step is **inferred** from its words.

Not in the data: the chances, the contents, the damage, the monsters and where the keys come from.

## Rules

- The server checks the distance, the selected box, the player's state, the key and one free place in the bag. The free place is checked before the roll, so a full bag gives nothing away and costs no key.
- One key is used for each try, whatever comes out. Key and contents are stored in one transaction. Damage and monsters come only after it.
- The damage never kills.
- A key has the type of a quest item, but no quest counts it. Everybody may pick it up from the ground. As for other items of that type, storages, shops and pets do not take it.
- The boxes stay. Several players can open the same one, each with an own key.
- Monsters out of a box leave no key.

## Local choices

```toml
[game.treasure-boxes]
key-percent = 0.5
treasure-percent = 50
damage-percent = 25
loss-percent = 20
contents = [
    { item = "ITEM_ETC_HP_POTION_05", amount = 20 },
    { item = "ITEM_ETC_MP_POTION_05", amount = 20 },
    { item = "ITEM_ETC_CURE_ALL_05", amount = 20 },
]
monsters = ["MOB_TQ_TOMBSTONEGHOST_CLON", "MOB_TQ_ROYALSOLDIER_CLON"]
```

- A wild monster on level 2 leaves one of the four keys in `key-percent` of all cases, for the player who killed it.
- What is left of 100 after treasure and damage brings two monsters.
- A treasure is one entry of `contents`, each equally likely. All four boxes have the same contents.

The owner has to decide about real contents. An unknown item in the list costs no key, closes the conversation and writes a warning into the log.

## Test with the official client

1. Go to level 2 of the tomb and talk to a box without a key. It says that a key is needed.
2. Set `key-percent = 100` on a test server and kill a monster there. Pick the key up.
3. Open the box of that key several times: potions, damage or two monsters. Each try costs one key.
4. Click "Confirm" on the pages for damage, monsters and the missing key. The window must close at the first click.
5. Fill the bag and try again. The box says so and the key stays.
