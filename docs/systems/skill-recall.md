# Scroll of Skill Restore

The 1.696 item action checks type 3/3/13 (`006E2E80`), fourth type 13 (`0088620B`) and parameter 1 equal to 5. The writer (`00887190`) sends `74F8` with one absolute bag slot, starting at 17. All 27 distinct enabled matches in the item tables are skill restore scrolls. Item 40557 has no level restriction. Item 42275 is for levels 1 through 100. The tooltip rows 5405 and 5414 in `textdata_object_5600.txt` describe full skill and mastery restoration. The [potion requests](item-extras.md) operate on individual skills or masteries.

With `item-extras` enabled the server checks the sender's bag, item type, parameter, level and player state. It sends only `B4F8` failure (`00DE4DE0`), byte 2 and a little-endian u16. Busy actions receive `181E`, an empty skill book with no raised masteries receives `184C` for a valid scroll, and other requests receive `183E`. No scroll, skill, mastery or balance changes. Full reset needs verified client synchronization and an atomic refund before enabling success.

## Official check

On an isolated 1.696 character with no learned skills or raised masteries, use 40557 in the first bag slot. Check whether the client sends `74F8 11` and receives `B4F8 02 4C 18`. Repeat with one learned skill and compare skills, mastery levels, points and the scroll after reconnect. Check the level boundary for 42275 separately. Record client-side refusals separately from server replies.
