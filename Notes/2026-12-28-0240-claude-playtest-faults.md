# Faults from the play test of 28 December

Claude (RobinNoop) · In progress · Roadmap "official-client compatibility", assigned by the owner. Faults seen in the official 1.696 client on build 099bc83.

**Branch and pull request:** `fix/playtest-faults`. Claim: https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8143056012

**Matching work in the other repository:** none so far.

**Files:** `silkroad-agent/src/game/{crafting,checkout,boosters}`, `game/academy/requests.rs`, `chat/guild.rs`, `chat/guild_extras/names.rs`, `crates/silkroad-protocol/src/{local_guild,academy,world}.rs`, docs. Packets `3101`, `B0F0`, `30FF`, `304E`, `7534`, `B47A`.

#186 changes titles, renaming and union parties. This branch stays out of those.
