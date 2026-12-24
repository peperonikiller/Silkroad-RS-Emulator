# Monkey and Grey Wolf

Priority 3. Enable the agent's existing `riding-horses` feature. No database migration is needed. This first pass covers the two unused scrolls below, one of each per player. A live iSRO 1.696 test of the new replies is pending.

| Item | Inventory reference | Spawn reference | Behavior |
| --- | --- | --- | --- |
| Monkey | 7489 | 7493 | Picks up nearby solo drops belonging to the owner and sends them to the owner's bag or wallet. |
| Grey Wolf | 7488 | 6106 | Assists the owner's attack on a reachable monster outside towns with skill 3824. |

The item and character tables supply the models and the wolf's first skill. The level-one attack rolls 23–25 damage at a four-second interval. The pickup interval (600 ms), pickup radius (10 m), assist radius (15 m) and follow offset are local choices. Party-allocated items, quest items, player-dropped and unowned loot are excluded. The owner receives kill credit. The wolf is the visible attacker.

## Client contract

The pre-change official test produced no visible pets. The agent previously handled riding scrolls only. The old log did not establish the exact payload of the failed clicks. Static inspection of the local 1.696 executable identified these paths.

- The item-use writer near `00888357` writes a slot and packed type. The agent validates the actual bag entry and returns `B04C` with one remaining. A rejected request leaves the scroll untouched.
- The owner receives `30C8` before the individual world spawn. The reader at `00754ED0` branches on the companion type. Only the attack pet carries growth fields. The pet tail links the source slot. There is no separate bag in this implementation.
- Nearby observers receive `3015` with the pet and owner names, owner ID and the attack-only state byte. See `009D27D0` and `009D2C25`. Movement uses the existing movement update. Wolf attacks use `B070` with the pet ID.
- The dismiss path at `00AC7D4E` uses `7116` with the companion ID. Only the owner can dismiss it. The agent answers `B116`, unlinks the owner's pet with `30C9` and removes the visible entity with `3016`.

## Live check

1. On 1.696, start with both unused items in the backpack. Right-click each once. Match the two `704C companion scroll` results with the two visible pets. Check that both items remain and an observer sees both pets.
2. Walk across a sector boundary and kill an ordinary monster solo. Check the wolf's animation, monster HP, kill credit, pickup, wallet and bag. Repeat with a full bag and party loot. Ineligible items should remain on the ground.
3. Dismiss one pet at a time, resummon, move a scroll, teleport, then log out and back in. Check for stale entities, missing items or duplicate loot. Repeat with the Rust client and swap the observer.

Companions are session based. Moving the source item, death or leaving the world ends the summon. Persistent pet growth, feeding, expiry, separate pet storage, pet combat damage received, manual pet orders and other scroll models remain outside this pass.
