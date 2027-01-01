# Scroll of Skill Restore

The 1.696 item action checks type 3/3/13 (`006E2E80`), fourth type 13 (`0088620B`) and parameter 1 equal to 5. The writer (`00887190`) sends `74F8` with one absolute bag slot, starting at 17. All 27 distinct enabled matches in the item tables are skill restore scrolls. Item 40557 has no level restriction. Item 42275 is for levels 1 through 100. The tooltip rows 5405 and 5414 in `textdata_object_5600.txt` describe full skill and mastery restoration. The [potion requests](item-extras.md) operate on individual skills or masteries.

The client has no message for a successful reset. The reader of `B4F8` (`00DE4DE0`) handles only byte 2 with a u16 error, and ignores every other first byte. Sending `74F8` sets a flag (`019DDE28`, set at `00887140`). While it is set, the reader of the hotbar in the character data (`00DD9EC0`) drops every entry of kind `I`, a skill, and the next save of the hotbar (`009F9BB0`) goes out without them and clears the flag. A refusal clears the flag too. So the client expects to load the character again after a reset. In the trial the client saved its old hotbar once more when it left the world. The server ignores it while the character loads and has cleared the skills itself.

## Server

With `item-extras` enabled the server checks the sender's bag, item type, parameter, level and player state. Then one transaction takes one scroll, removes every skill that was learned from a mastery, sets all masteries to 0 and pays back all their skill points. Skills without a mastery stay. After the commit the server answers `B4F8 01`, clears the skills of the saved hotbar and spawns the character again at the same place, as it does for a job outfit. A player who died meanwhile spawns again after the revival.

Refusals are `B4F8 02` and a little-endian u16: `181E` for a busy player, `184C` if nothing was learned, `183E` for everything else. A buff of the player's own skills that still runs is refused with `183E`, as for the [potion](item-extras.md), because it would outlive its skill.

Not verified against a live official server: the first byte `01`, the place of the new spawn, and what happens to running buffs.

## Official check

1. Character with skills, masteries and skill shortcuts, scroll 40557 in the bag. Use it and confirm. The world loads again, the skill window is empty, the points are back and the hotbar holds no skill.
2. Sign out and in. Everything stays as it was, and the scroll is gone.
3. Use a second scroll without any skill or mastery. The client shows a refusal and the scroll stays.
4. Scroll 42275 above level 100 is refused.
