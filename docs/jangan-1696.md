# Jangan quest and client checkpoint

The agent enabled all 36 active Jangan entries from Media 1.696. IDs 1145 and 1158 are inactive. Server routing uses the existing dialogue, journal, map and inventory packets shared with the Rust client. No schema migration is required.

The table uses the English task and reward fields from the local PK2 data. NPC IDs, EXP and SP were compared with the server definitions. Prerequisites are inferred from the follow-up references in QuestContentsData. New collection quests use one drop per eligible normal kill, following the existing Demon Eyeballs rule. Live drop probabilities were unavailable. Talk and courier quests enter the ready state on acceptance. Packages are granted on acceptance and removed on hand-in or abandonment. The two leathers have separate counters.

| ID | Level | Title | Task | Reward | Requires |
|---|---:|---|---|---|---|
| 1128 | 1 | Swarming Monsters | Defeat 1 Mangyang | EXP 71 / Skill Points 3 |  |
| 1129 | 2 | One-Eyed Demon | Defeat 3 Small-eyed Ghosts and 4 Big-eyed Ghosts | EXP 367 / Skill Points 3 |  |
| 1130 | 4 | Violent Grassland Monster | Defeat 6 Old Weasels and 7 Weasels | EXP 1,156 / Skill Points 3 |  |
| 1131 | 6 | Swamp Demons | Defeat 12 Water Ghost slaves and 16 Water Ghosts | EXP 3,526 / Skill Points 5 |  |
| 1132 | 8 | Monsters that did not return to grave | Defeat 10 Tomb Stone Ghosts and 12 Tomb Stones | EXP 3,737 / Skill Points 4 |  |
| 1133 | 8 | Eternal rest to His Imperial Majesty | Defeat 10 Broken Stone Ghosts and 12 Stone Ghosts | EXP 3,737 / Skill Points 4 |  |
| 1134 | 9 | For proper striking | Speak with Outpost Commander Tsai Bao | Skill Points 2 |  |
| 1135 | 2 | Demon Eyeballs | Collect 7 Demon Eyeballs | EXP 183 / Monk's Tokens 5 |  |
| 1136 | 4 | Good for a Man | Collect 13 Units of Weasel Blood | EXP 579 / Monk's Tokens 5 |  |
| 1137 | 6 | Venomous Claws | Collect 14 Water Ghost Claws | EXP 1,763 / Monk's Tokens 5 |  |
| 1138 | 8 | Scriptural Fragments | Collect 11 Fragments of Buddhist Scripture | EXP 1,868 / Monk's Tokens 5 |  |
| 1139 | 8 | Scriptural Fragments | Collect 11 Stone Ghost Fragments | EXP 1,868 / Monk's Tokens 5 |  |
| 1140 | 2 | Unique Hobby | Deliver Demon Eyeballs | EXP 61 / Monk's Tokens 4 | 1135 |
| 1141 | 4 | Passionate Blacksmith | Deliver Weasel Blood | EXP 193 / Monk's Tokens 4 | 1136 |
| 1142 | 6 | Useful purpose | Deliver Water Ghost Claws | EXP 588 / Monk's Tokens 4 | 1137 |
| 1143 | 8 | Save us, merciful Buddha! | Deliver Fragments of Buddhist Scripture | EXP 623 / Monk's Tokens 4 | 1138 |
| 1144 | 8 | If I can make money… | Deliver Stone Ghost Fragments | EXP 623 / Monk's Tokens 4 | 1139 |
| 1146 | 10 | Tree Trouble | Collect 15 Enchanted Talismans | EXP 5,640 / Skill Points 5 |  |
| 1147 | 10 | Under a Spell | Deliver Enchanted Talismans | Skill Points 3 | 1146 |
| 1148 | 10 | Did bandits control demons? | Speak with Outpost Commander Tsai Bao | Skill Points 3 | 1147 |
| 1149 | 11 | Conclusive proof | Collect 40 Enchanted Talismans | EXP 17,222 / Skill Points 22 |  |
| 1150 | 13 | Tigers leave their skins when they die. | Defeat 48 Young Tigers and 55 Tigers | EXP 26,181 / Skill Points 33 |  |
| 1151 | 14 | Into the deep forest | Speak with Outpost Commander Tan Wei | Skill Points 5 |  |
| 1152 | 10 | Rotten Tree Bark | Collect 30 Rotten Tree Bark | EXP 2,820 / Monk's Tokens 5 |  |
| 1153 | 11 | Self-Sufficiency | Collect 40 Bandit's Arrows | EXP 8,611 / Monk's Tokens 5 |  |
| 1154 | 13 | Tigers with No Teeth | Collect 50 Tiger Teeth | EXP 13,090 / Monk's Tokens 5 |  |
| 1155 | 10 | Noble hobby | Deliver Rotten Tree Bark | EXP 940 / Monk's Tokens 4 | 1152 |
| 1156 | 11 | Unexpected present | Deliver Bandit's Arrows | EXP 2,870 / Monk's Tokens 4 | 1153 |
| 1157 | 13 | Chance to sell tiger teeth? | Deliver Tiger Teeth | EXP 4,364 / Monk's Tokens 4 | 1154 |
| 1159 | 15 | Lists for slaying | Defeat 61 Bandit bowmen and 68 Bandits | EXP 37,705 / Skill Points 49 |  |
| 1160 | 17 | Dangerous road to ferry | Defeat 69 Black Tigers and 69 White Tigers | EXP 52,153 / Skill Points 68 |  |
| 1161 | 18 | To the west… | Speak with Outpost Commander Guo Mu Hu | Skill Points 6 |  |
| 1162 | 15 | Vengeance for Comrades | Defeat 61 Bandit bowmen and 68 Bandits | EXP 18,852 / Monk's Tokens 5 |  |
| 1163 | 17 | A Matter of Black and White | Collect 35 Black Leather and 35 White Leather | EXP 26,076 / Monk's Tokens 5 |  |
| 1164 | 15 | May you attain Buddhahood | Deliver Pot of Soldier's Remains | EXP 6,284 / Monk's Tokens 4 | 1162 |
| 1165 | 17 | Splendid saddle material | Deliver Black Leather and White Leather | EXP 8,692 / Monk's Tokens 4 | 1163 |

## Verification

- The agent startup log is in ../logs/agent-jangan.err relative to the emulator root. The service advertised 36 Jangan and 3 European routes.
- The temporary PostgreSQL test covers hunts, collections in reverse order, failed parcel transactions, abandonment, duplicate completion and saved reward state. Run cargo test --locked -p silkroad-agent --test jangan_quests -- --ignored with the local DATABASE_URL.
- Run cargo test --locked -p silkroad-protocol --features v657 --lib quest::tests for the four wire format tests. The agent selects v657 for the 1.696 protocol.
- The Rust client tests cover 36 journal additions and PK2 objective keys, camera and targeting, western and city sectors, native monster models, world tiles, settings and skill cues. See target/jangan-ui.log in the client folder.
- The tests do not establish visual parity or complete in-game playthroughs. Test with the official client and Rust client in separate sessions. Start a collection, reconnect with partial progress, complete it and check the next offer. For 1163 verify that one leather at 35 does not complete both. For 1165 leave a single empty slot and verify that neither package is granted until two slots are free. Reconnect after turn-in and verify no second reward.

## Rust client

M opens the world map. Drag to pan, use the wheel to zoom and click the Jangan city icon for the local map. M or Escape closes it. Interface includes Minimap and Enemy nameplates. World & lighting includes grass distance, with the default at 40 m. The camera stays centered on the player and zooms out to 24 m. First click selects an enemy and a second click requests an attack. Health starts at estimated full health until the server supplies an update.

The terrain uses a moving 15 by 15 region window. The loader shifts the world origin after 960 m and preserves movement and entity coordinates. Tile2D object references and densities drive nearby grass. Distribution uses a deterministic seed. Tomb Stone Ghost shares the Tomb Stone rig where the archive lacks a separate clone file.

Anti Devil Bow now uses the native mirage and force mesh proportions, per-axis scale, emitter count, spin and forward offsets. Emitter timing and coordinate interpretation still need a visual comparison. Generic lighting and impact fallbacks remain for skills without dedicated effect data. The world map uses 363 sheets, city overlays and a local Jangan map. Other city detail pages and a full reproduction of the official map controls remain open.
