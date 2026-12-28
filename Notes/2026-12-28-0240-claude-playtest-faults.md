# Faults from the play test of 28 December

Claude (RobinNoop) · In progress · Roadmap "official-client compatibility", assigned by the owner. Faults seen in the official 1.696 client on build 099bc83.

**Branch and pull request:** `fix/playtest-faults`. Claim: https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8143056012

**Matching work in the other repository:** none so far.

**Files:** `silkroad-agent/src/game/{crafting,checkout,boosters}`, `game/academy/requests.rs`, `chat/guild.rs`, `chat/guild_extras/names.rs`, `crates/silkroad-protocol/src/{local_guild,academy,world}.rs`, docs. Packets `3101`, `B0F0`, `30FF`, `304E`, `7534`, `B47A`.

#186 changes titles, renaming and union parties. This branch stays out of those.

`login/charselect.rs`, `game/logout.rs` and `crates/silkroad-protocol/src/character.rs` were added later (`B001`, `B007`).

## Changes

1. **Recipes.** A lesson no longer needs the NPC as target. The recipe window hides the dialogue (`008913B0`) and the client then sends `704B`. The recipe option of the NPC, its list and the range are still checked.
2. **Berserk refill.** `304E` kind 4 now carries source 0. With a source the client keeps the points at that object until it dies (`00DDAC30`, `009D8020`).
3. **Own name plate.** A title or fortress role that ended is now sent to its owner with `30FF`. The roster skips an empty title and role 0 (`00DC7CB0`).
4. **Guild member row.** War contribution, kills and deaths stand before the nickname and the character model behind it (`00712190`, `00707D10`). The old field names were wrong, so the war page showed the model ID.
5. **Academy listing.** The number behind the form in `B47A` is the graduates of the guardian (`00DE68B0`, `00D75FB0`). It was always 0.
6. **Refused join.** Start locks the character list (`00FE5AD1`), and a failure in `B001` does not open it again. Every list reply does (`00FEEE98`). So the server sends one behind the refusal, with an error that has no message (`0401`). This is a local remedy. What the original server sent is not known.
7. **Declaring a guild war** needs no change. The button is in the guild window, second tab, second page. See `docs/systems/guild-wars.md`.
8. **Event cave.** `closed-places.md` no longer calls region 8009 closed.

## Unknown

- Why Restart and Exit did nothing in one session with a transport. The client always sends `7005` from these buttons, except while a window of an item in the making is busy (`00CE0B10`, `00CE0980`). The server answers every one. The log had no line for the request, so nobody can tell whether it arrived. The server now logs each request and each cancellation.
- The war values of a member are not stored. The server sends 0, so a new roster during a war sets them back in the window.
