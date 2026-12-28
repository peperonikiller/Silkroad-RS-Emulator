# Fortress and guild faults from the play test

Claude (RobinNoop) · In progress · Assigned by the owner, faults with the official 1.696 client in the fortress war (server first). Spawn message of the pulleys, rights of the guild master, the smith's clock, mercenary scrolls.

**Claim:** https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8163898046

**Branch and pull request:** `fix/fortress-playtest`

**Matching work in the other repository:** none

**Files and packets:** `crates/silkroad-protocol/src/{spawn,fortress}.rs`, `silkroad-agent/src/{comp,game}/visibility.rs`, `game/mercenaries.rs`, `game/fortress`, `chat/guild.rs`, docs/systems. Packets `3019`, `B05E`, the role in `3101`, `3103`, `30FF`. #204 also changes `spawn.rs` and `visibility.rs`, in other places.
