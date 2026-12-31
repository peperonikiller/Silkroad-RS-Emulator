# Rusty Rat retirement

RustyRoad 1.712 retires both the test monster and the fountain NPC. Their definitions and spawn references are absent from the live packs. The native patch replaces retired files with empty entries because older launchers cannot unlink them. Keep the Rust launcher archives and the native update on the same build. Do not use the historical instructions below on current packs.

## Historical GM test

Run the launcher to install RustyRoad 1.708, then enter a field with a GM character and use `/LOADMONSTER MOB_RUSTY_RAT 1`. Attack the rat to start combat. Use a character that can survive at least four attacks. Check the name, moving chest and jacket, and the full fall after death. Ordinary Manyangs should still have their original appearance.

Reference 60001 is a level 10 test creature with 3,000 HP. Each rat cycles through Hook Slash (60101), Overhead Chop (60102) and Saber Lunge (60103). All three are single physical strikes. The combo advances when the attack executes. The normal GM audit and owner removal controls apply. There is no automatic spawn or event payout. Test summons are excluded from ordinary kill rewards. These stats are for testing and can be tuned separately when the event is designed.

## Preparing a matched release

Run `python tools/rusty_rat.py SOURCE MODEL OUTPUT` with a clean output directory. SOURCE contains the extracted UTF-16 table lists and their parts from the 1.706 baseline, including item data for collision checks. MODEL contains the private V3 native export with direct joint tracks for both life and death. The two prototype descriptors are renamed to standalone rat paths. Keep game files and exports outside Git.

Rebuild from a clean baseline. The tool writes 12 Media table files and 41 Data assets. Release tooling adds the matching version file last. The 1.708 launcher manifest uses 1.706 as its base. Version 1.707 was a private trial. Deploy matching server packs and game agent together and require the new client version at the gateway. No database migration or game executable change is required.

The agent's `recovery_probe` scenario `rusty-rat` checks the reference and first four attacks on an isolated GM account. It requires the matching server data. Never run the probe against player accounts.

## Rusty the Rat at the fountain

RustyRoad 1.710 adds NPC_RUSTY_RAT (60002) at the center of the displayed world cell X 6425, Y 1053 in Jangan. The standard talk menu opens an informational greeting with one exit choice. He has no shop, quest, reward, combat or inventory action. The original GM monster and its animations are unchanged.

Use a clean 1.709 textdata export and the private V3 Data payload to prepare the delta with `python tools/rusty_fountain.py TABLES V3_DATA OUTPUT`. Run the normal release steps to add sv.t last. Both the agent and the launcher need matching data. The greeting uses TextQuest_OtherString so its path is supported by the gateway. The two new idle clips share the existing rig. Rusty turns his head, sniffs three times and hops twice.

For verification, load the staged pack with the ignored test `jangan_services_match_the_packed_town`. In the official client update through the launcher, approach the fountain near the storage keepers, select Rusty and talk. Check his name, greeting, exit and both idle loops. Confirm that he faces the plaza, stands on the pavement and remains selectable after re-entering town.
