# Faults from the play test of 28 December

Claude (RobinNoop) · Handoff · Roadmap "official-client compatibility", assigned by the owner. Faults seen in the official 1.696 client on build 099bc83.

**Branch and pull request:** `fix/playtest-faults`, draft pull request of the same name. Claim: https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8143056012

**Matching work in the other repository:** none so far.

**Files:** `silkroad-agent/src/game/{crafting,checkout,boosters,hwan}`, `game/academy/requests.rs`, `chat/guild.rs`, `chat/guild_extras/names.rs`, `crates/silkroad-protocol/src/{local_guild,academy,world}.rs`, docs. Packets `3101`, `B0F0`, `30FF`, `304E`, `7534`, `B47A`.

#186 changes titles, renaming and union parties. This branch stays out of those.

`login/charselect.rs`, `game/logout.rs` and `crates/silkroad-protocol/src/character.rs` were added later (`B001`, `B007`).

## Changes

1. **Recipes.** A lesson no longer needs the NPC as target. The recipe window hides the dialogue (`008913B0`) and the client then sends `704B`. The recipe option of the NPC, its list and the range are still checked.
2. **Berserk refill.** `304E` kind 4 now carries source 0. With a source the client keeps the points at that object until it dies (`00DDAC30`, `009D8020`). The empty gauge after activation had the same source and is corrected too. That one was found by reading, not in the test.
3. **Own name plate.** A title or fortress role that ended is now sent to its owner with `30FF`. The roster skips an empty title and role 0 (`00DC7CB0`).
4. **Guild member row.** War contribution, kills and deaths stand before the nickname and the character model behind it (`00712190`, `00707D10`). The old field names were wrong, so the war page showed the model ID.
5. **Academy listing.** The number behind the form in `B47A` is the graduates of the guardian (`00DE68B0`, `00D75FB0`). It was always 0.
6. **Refused join.** Start locks the character list (`00FE5AD1`), and a failure in `B001` does not open it again. Every list reply does (`00FEEE98`). So the server sends one behind the refusal, with an error that has no message (`0401`). This is a local remedy. What the original server sent is not known.
7. **Declaring a guild war** needs no change. The button is in the guild window, second tab, second page. See `docs/systems/guild-wars.md`.
8. **Event cave.** `closed-places.md` no longer calls region 8009 closed.

## Unknown

- Why Restart and Exit did nothing in one session with a transport. The client always sends `7005` from these buttons, except while a window of an item in the making is busy (`00CE0B10`, `00CE0980`). The server answers every one. The log had no line for the request, so nobody can tell whether it arrived. The server now logs each request and each cancellation.
- The war values of a member are not stored. The server sends 0, so a new roster during a war sets them back in the window.

## Verification

- Tests written first and seen failing: `a_lesson_needs_a_teacher_nearby_and_no_target`, `the_own_plate_loses_a_title_or_role_that_ended`, `a_new_listing_shows_the_graduates_of_the_guardian`. The others were written with the change: `member_rows_carry_the_war_values_before_the_nickname_and_the_model_after_it`, `a_gauge_without_a_kill_has_no_source`, `a_refused_join_opens_the_character_list_again`, and the source in the refill tests.
- The result of the full test run stands in the pull request.
- **Official client: not tested.** The layouts were read from the 1.696 client.
- Rust client: not changed and not tested. It does not use the renamed guild fields.

## Next, in the official client

1. Open "Learn Recipe" at an accessory NPC and learn one. Walk away with the window open and try again. That must fail.
2. Use a Berserker Regeneration Potion, then the refill of Energy of Life. The five beads must light up at once, and Tab must work. They must go dark when the berserk look starts.
3. Hand the guild to an officer. The new master's own name must lose "Officer" without a new sign-in.
4. Open the war page of the guild window. All three values must be 0.
5. Publish an academy listing as a guardian with a graduate. The own row must show the number.
6. Join with a character that the server refuses. After the message, the buttons of the list must work.
7. Declare a guild war on the second page of the second tab.
8. If Restart or Exit does nothing, look for "Exit requested" in the server log.
