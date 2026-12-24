# Native Academy roster

Codex - Handoff - Roadmap priority 11, stage 3 official verification and stage 4 Rust comparison

**Branch and pull request:** feature/academy-native-roster, local only

**Matching work in the other repository:** Rust 9cf85cb unchanged.

**Files and packets:** silkroad-agent game/join, chat and net, silkroad-protocol academy_roster, docs/academy.md. Native 0x3C81 is separate from matching (0x747D) and the private Rust request (0x7F72).

## Changes

With SILKROAD_LOCAL_ACADEMY=1 the agent loads the signed-in character's active roster after FinishLoading. It checks role limits and includes current levels and connection state. No new migration. Restart the agent and reconnect to receive the snapshot.

## Verification

On the isolated server, log in a level 60 guardian and a level 40 apprentice enrolled at 10. Press L on each. Before the fix the official 1.696 apprentice saw blank slots despite both memberships persisting. After restarting the agent the Rust guardian showed both names, correct roles, levels and entry levels, zero graduates and zero Honor.

After reconnecting both players the agent logged two deliveries of two rows each. The official 1.696 Academy panel now showed both names and portraits, Guardian and Advanced Apprentice (IV), and a graduation control. Level labels showed Lv0(60) and Lv0(40). The leading zero and guardian's white square remain unexplained. Verify these fields before claiming display parity. Both test memberships persisted without graduation.

The matched offline build copy used local sr_formats and its adjusted lockfile. Workspace check and agent build passed. Agent, protocol and persistence library and binary suites passed 226 with 50 ignored. The v657 roster wire test and a disposable database lifecycle test also passed. The original checkout's locked dependency resolution remains unverified.

## Next

Verify live member changes, assistant display and nonmember isolation in the official client. Treat unknown fields as provisional. Native graduation and settlement remain unsupported. No graduation was attempted with this pair.
