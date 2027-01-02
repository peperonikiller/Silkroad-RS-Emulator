# Transport sale in the 1.696 client

A player can sell an empty trade transport to a stable. Summon it, get off, open the shop of a stable keeper and hold Ctrl while you click the portrait of the transport next to the map. The client asks first, then sends `70C7` with the NPC and mode 3. The transport has no ID in this request: it is the one that the sender leads.

The client offers this only at an NPC whose `B045` has menu bit `0B` (00DBF3CE). Otherwise it says that the shop does not trade this item and sends nothing. The agent gives the bit to every stable with a shop. It adds no menu entry.

**Price (owner's rule).** Half of what the shops of this server ask for the scroll, rounded down. The lowest shop price counts. That gives 400 to 2,700 gold for the scrolls 43087 to 43101. A scroll that no shop sells for gold cannot be sold. The question of the client always shows 10 gold, because it reads column 31 of the character data. The gold that arrives is the half.

**What happens.** The gold, the scroll and the stored transport change in one transaction. The scroll goes too, because it would call the same transport again and bring gold without end. The sale is final and does not appear in the buyback list. Afterwards the client gets `B0C7` 1, the removal of the scroll (`B034/0F`) and the new amount of gold, and the transport leaves for everybody who sees it. If the saved gold, scroll or transport differs, nothing changes and the player has to sign in again.

The agent checks the transport, its owner, the distance, cargo, riding, a recent hit, the matching scroll and the open shop. Every NPC with `_HORSE` in its code is a stable. A transport called by a job skill has no scroll and cannot be sold.

| Code | Reason |
| --- | --- |
| 4406 | No available transport |
| 4407 | No control, conflicting state or invalid shop |
| 4409 | Riding |
| 440A | Not a stable, or nothing that can be sold |
| 440B | Cargo or active trade |

The hint `SRO_MSGTIP_67` of the client names the stable and the empty inventory. What an official server pays, and whether it takes the scroll, is not known.
