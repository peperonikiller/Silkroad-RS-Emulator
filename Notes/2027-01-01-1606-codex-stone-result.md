# Stone results and bot release

Codex (Pep) · Handoff · [Contributor claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8292068540)

Stage 4, official 1.696 server, fix/stone-result-0101. Verify the updated bot release, then check the stone reply and display the rolled option and its previous value. Scope includes silkroad-agent/src/game/alchemy/stones, result handling and portal download metadata where needed. No client, F10 or pack edits.

Published [RustyRoadBot v1.0.1](https://github.com/Coldsac/RustyRoadBot/releases/tag/v1.0.1) with source from the same tag using the portal download manager. Pinned the new ZIP because the earlier package used the higher upstream application version 2.10.1. Kept the earlier file for rollback. The 37,114,475 byte ZIP matched the GitHub SHA-256 and both archives passed CRC and public HTTPS download checks. No bot executable was run or included in Git.

The old method 04 reply left out the requested magic option. The 1.696 text catalog also contains the built-in enhancement message about endurability. Report the primary option and both values, including reduced and identical rolls. Notify the character privately only after persistence. Check the Y window separately for any extra built-in line.

Checked the workspace and built the agent using the locked dependencies. Server suite passed 1,918 with 399 ignored. Ran six separate official Media and database checks, all passed. Used temporary PostgreSQL tables for first and repeat INT/STR on +5 equipment with a catalyst. Saved stat values matched the reply, reinforcement remained +5 and one of each material was spent. Tested 820 ordinary stones for compatible targets. For a manual check, use Y to add INT or STR to +5 equipment and compare the notice with the tooltip after reconnect. No armed GUI client available. No migration or Rust change needed. Restart the game agent after merging.

[PR #341](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/341)
