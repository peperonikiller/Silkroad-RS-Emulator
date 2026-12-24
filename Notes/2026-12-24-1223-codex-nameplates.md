# Overhead names and guild membership

Codex · Handoff · Owner requested overhead character names, guild nicknames, worn titles and fortress details.

**Branch and pull request:** feature/rustyroad, local changes on 6ebf316.

**Matching work in the other repository:** [paired note](https://github.com/peperonikiller/Silkroad-Rust-Client/blob/main/Notes/2026-12-24-1223-codex-nameplates.md).

**Files and packets:** silkroad-agent/src/chat/guild.rs, guild_extras/{names,tests}.rs and crates/silkroad-protocol/src/guild_events.rs. Character spawn, 30FF/3100, 3101, 3103, B602, 385F/0E.

## Changes

Local guild subscribers never see a self spawn and their abbreviated guild roster omits their nickname and role. Send the existing guild plate to those owners on subscription and changes only. The native client already has the full roster. No new wire fields or database changes.

## Verification

Official 1.696 inspection used the local executable and PK2 tables with the reader findings in the server docs for guild extras, guild roles, titles and fortress war. The full Ghidra analysis timed out. 00A114E0 reads the guild before the ID and nickname. The worn title uses B602 kind 1. Siege positions are separate from the battle mark. No new live official-client comparison.

Server tests passed (682 agent, 12 persistence, 170 protocol). Verified late local subscription and removal, and no duplicate self update for native clients. Agent 3299E2B4CA26 deployed through the idle dashboard restart. Only test fixtures changed after this build.

Rust client tests covered group spawn, local plate changes and worn title removal. The PK2 check read all six badges and their localized names. The initial live test showed invisible names despite passing packet tests. After excluding the row, label and badge from scene visibility, 313 regular tests passed including the new filter test. Ran the extra single/group packet check as well. Visually verified both characters, the guild with nickname, title and fortress badge at 3440x1440 using --terrain --preview --peers-preview --hud-preview. Reopened NVIDIA build D45FC9DA9457. The preview used synthetic membership and rank, with no character edits. Verified live in the Grassland on the NVIDIA build. The local guild line was centered above the white character name. The subsequent styling pass changed guilds to orange, fortress tags to blue and titles to bold yellow.

## Next

Verify guild changes with two real players. No battle rank award logic was added. Live rank display needs a nonzero battle mark. Use --terrain --preview --peers-preview --hud-preview for a sample plate without changing the database.
