# Rusty Rat GM test

Run the launcher to install RustyRoad 1.708, then enter a field with a GM character and use `/LOADMONSTER MOB_RUSTY_RAT 1`. Attack the rat to start combat. Use a character that can survive at least four attacks. Check the name, moving chest and jacket, and the full fall after death. Ordinary Manyangs should still have their original appearance.

Reference 60001 is a level 10 test creature with 3,000 HP. Each rat cycles through Hook Slash (60101), Overhead Chop (60102) and Saber Lunge (60103). All three are single physical strikes. The combo advances when the attack executes. The normal GM audit and owner removal controls apply. There is no automatic spawn or event payout. Test summons are excluded from ordinary kill rewards. These stats are for testing and can be tuned separately when the event is designed.

## Preparing a matched release

Run `python tools/rusty_rat.py SOURCE MODEL OUTPUT` with a clean output directory. SOURCE contains the extracted UTF-16 table lists and their parts from the 1.706 baseline, including item data for collision checks. MODEL contains the private V3 native export with direct joint tracks for both life and death. The two prototype descriptors are renamed to standalone rat paths. Keep game files and exports outside Git.

Rebuild from a clean baseline. The tool writes 12 Media table files and 41 Data assets. Release tooling adds the matching version file last. The 1.708 launcher manifest uses 1.706 as its base. Version 1.707 was a private trial. Deploy matching server packs and game agent together and require the new client version at the gateway. No database migration or game executable change is required.

The agent's `recovery_probe` scenario `rusty-rat` checks the reference and first four attacks on an isolated GM account. It requires the matching server data. Never run the probe against player accounts.
