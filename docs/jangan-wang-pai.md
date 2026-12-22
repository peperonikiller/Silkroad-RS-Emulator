# Outpost Commander Wang Pai

The four normal hunts use NPC 38972. QuestData_1250 supplies minimum levels. QuestContentsData and quest.txt identify objectives and NPCs. SN_CON, SN_PAYCON and SN_TALK supply the counts, advertised rewards and dialogue stages. All use accept lines 01 to 03, in-progress line 04, turn-in line 05 and ready line 06.

| ID | Level | Quest | Objectives in order | EXP | SP |
|---|---|---|---|---:|---:|
| 1130 | 4 | Violent Grassland Monster | 6 Old Weasels, 7 Weasels | 1156 | 3 |
| 1131 | 6 | Swamp Demons | 12 Water Ghost Slaves, 16 Water Ghosts | 3526 | 5 |
| 1132 | 8 | Monsters that did not return to grave | 10 Tomb Stone Ghosts, 12 Tomb Stones | 3737 | 4 |
| 1133 | 8 | Eternal rest to His Imperial Majesty | 10 Broken Stone Ghosts, 12 Stone Ghosts | 3737 | 4 |

The local rules use the existing race, level, completion and map availability checks. Additional prerequisite chains have not been confirmed. The Rust journal issues 0x70D9 only after confirmation, then handles 0xB0D9 and 0x30D5 from the agent.

Run cargo test --locked -p silkroad-agent --test jangan_quests -- --ignored against local PostgreSQL to exercise the persistence repository in temporary tables. The test supplies objective counts and reward values directly and does not simulate NPCs, combat or rendering.
