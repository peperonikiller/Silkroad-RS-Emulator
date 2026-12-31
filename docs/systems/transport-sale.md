# Transport sale in the 1.696 client

Dragging a transport onto the shop sends 70C7 with the NPC identifier and mode 3. The transport belongs to the sender and has no ID in this request. The agent checks the active cart, its owner, distance, cargo, mount status, matching scroll and active shop. The menu stays hidden. Even an eligible request returns B0C7 refusal 440A. No transaction, gold, despawn or scroll removal occurs.

| Code | Reason |
| --- | --- |
| 4406 | No available transport |
| 4407 | No control, conflicting state or invalid shop |
| 4409 | Riding |
| 440A | Sale unavailable |
| 440B | Cargo or active trade |

The client hint SRO_MSGTIP_67 and a [2011 guide transcription](https://www.silkroadonline.de/allgemein/allgemeines-ber-silkroad/35736-blaue-guide/) require an empty transport at a stable. The client displays 10 gold for a trade transport. Neither the display nor the hint establishes the fate of the reusable scroll. Paying on dismissal alone would permit repeated sales.

Before enabling payment, verify the wallet, scroll, stored transport and observer state before and after a real sale and reconnect. Any permanent retirement must commit together with payment. A second request must never pay again.
