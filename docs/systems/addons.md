# Personal addon feed

The Rust client can opt in after joining a character. Only loopback and the configured RustyRoad community host are eligible. The client uses ordinary world packets everywhere else. The server never sends extensions to unsubscribed connections.

- 7F73 contains one byte. Send 1 to enable version 1 or 0 to disable. Other versions do not subscribe.
- BF73 is three little-endian u32 values. An all-zero acknowledgement switches the client from estimates to the personal feed. A damage report contains the actor, skill reference and actual HP lost by one target after resolving the attack. A companion strike may carry the companion actor ID. There is no target selection, remote player lookup or world mutation in the API.
- Only player-sourced attacks resolved by the direct damage handler are reported. Periodic status damage is separate. The server clears subscriptions when the connection is discarded.
- Quests, map markers, session progression and bag counts come from normal player updates. The server never receives Lua source.

The official 1.696 client uses the separate native winter mission packet 34F2 independently of this opt-in feed.
