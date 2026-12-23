# Skills, party support and Egypt quests

Local client and server, December 22, 2026. This report covers the 1.696 data installed here. The F10 mall is still reserved for a later pass.

## Movement during buffs

The 1.696 data has 32 sustained Grass Walk ranks in groups 260, 262 and 769. Their Lightning movement skill codes and speed modifier identify them at runtime. The agent keeps the active movement goal and its queue when the cast succeeds and sends the speed change to the caster and observers. The 20 teleport ranks in groups 261 and 768 still use their own destination. Ordinary support casts such as Concentration still stop the caster. Rejections leave travel unchanged.

To verify, start a long run, activate Grass Walk and then use Concentration before arrival without clicking the ground again. On the disposable two-connection server, Grass Walk rank 113 and the highest ranks 1286, 1308 and 19655 all preserved travel. Both connections saw the skill and speed increase, followed by the stop on skill 119. The automated pack check is `packed_grass_walk_speed_ranks_keep_moving`. Visual comparison with the official client is pending.

## Using the Rust client

- Select another player in the world or select a party member by name, then use a compatible skill. Select a fallen player for resurrection. Escape clears the target. A ground skill takes a second click on terrain.
- A prepared support spell waits for release before playing its impact. An interrupted cast clears pending cues. The server rechecks life state, group membership, range and visibility where required before applying the effect. The revival offer expires after 30 seconds and can be answered once.
- The status strip shows up to 12 timed icons. Open the full status list for additional pages. Timers reuse server tokens and remaining time after a world reset. A fresh login still depends on what the server persists for each effect.
- Speed drugs, including Drug of Typhoon, use their rank-specific effects. The packed running effect supplies the green ring and the local green light. Check the effect when moving, standing, teleporting and after expiry.
- Options → Audio controls the skill effect volume. The default is 60%. Playback uses a bounded audio worker with distance attenuation. Casting, impact, weapon, defense and critical sounds use the Media tables and WAVs in Data.
- The Actions window can toggle sitting and request the player's consignments. Chat supports `/sit`, `/walk`, `/run` and `/trades on` or `/trades off`. The trade preference is per session. The server currently returns an empty consignment list. Selling through that system remains unfinished.

## Packed skill coverage

The test loads all active ranks exposed by the skill book. Counts overlap. A rank can combine a particle, a model, a weapon trail and audio.

| Check | Result |
| --- | ---: |
| Active player skill ranks | 5,941 |
| Ranks with a direct visual cue | 5,902 |
| Ranks with at least one drawable particle assignment | 5,370 |
| Ranks with a skill sound or attack weapon assignment | 5,884 |
| Decoded textures and meshes in the effect library | 655 and 168 |
| Decoded WAV files and sound sets | 324 and 1,008 |
| Animation clips sampled across four rigs | 440 |

Every particle entry in the tested effect library had a drawable layer. Some missing textures use related variants from the installed pack. Where the animation has no hit timing, the multi-hit fallback interval is 160 ms. Server releases and confirmed hits remain authoritative. These tests establish data coverage. Visual appearance, timing and audible playback still need comparison in play.

The 39 ranks without a direct visual assignment are Rogue hiding A–C, Bard dance with music A, two Warlock spell families, and the trade pocket, pipe and bugle families. The 57 without a skill sound or attack weapon assignment are the four Chinese Water physical and magical families, the sword, spear and bow damage-divide families, Bard dance with music A and the same two Warlock families. Some rows specify no effect. Check the official presentation before adding more fallbacks.

## Server behavior and regression coverage

Party healing prioritizes injured eligible characters and respects the target cap and secondary scaling. Periodic heals stop with their originating buff. Tests exercise the eight-target Cleric heal, Bard speed, cancellation and replacement, rejected dead and out-of-range targets, and resurrection consent. High-level Cleric skills 10273 and 10274 are learnable again. The internal status 10272 no longer occupies their skill-book cell. Special resurrection keeps its linked status through the offer and applies it only when an accepted revival resets the character. The packed statuses checked for 10267, 10273 and 10274 last 120 seconds. Individual special stat formulas and simultaneous two-client behavior still need verification.

## Quests

The server adds 116 one-time Egypt quests, IDs 424–539, through Apis. They cover 24 conversations, 38 package deliveries, 8 hunts and 46 collections. Of those, 74 have prerequisites. The Rust journal previews gold rewards separately from fees. Completion validates the turn-in and updates gold and inventory in the same database transaction. Tests cover duplicate attempts, stale inventory and reward limits.

The loaded world offers 454 quests across both origins, up from 338. There are 484 rules among 1,248 published records. Of the other 794 records, 18 need unavailable targets, 12 are blocked by prerequisites and 764 still need rules. Egypt collections currently use guaranteed credit on eligible kills because the files omit the official drop rates. The next story step needs the Sphinx encounter. Repeatable training needs persistent cycle and payout tracking.

See the [quest index](quest-coverage.tsv) and [quest rules](npc-quests.md) for individual records and the data checks.

## Verification on the local installation

- The standard Rust client and NVIDIA play build compiled. The NVIDIA launch copies have identical hashes.
- 172 offline client tests and two live session tests passed. After the server restart, the Rust session read a four-character roster. SilkyTest confirmed NPC dialogue and five supplier choices without claiming an item, rejection of unsolicited rewards, the consignment query, sitting and standing.
- 138 agent, protocol and persistence tests passed. Nine additional packed-data and database tests and three isolated quest integration tests also passed. The Egypt generator matched all 116 checked-in records. The restarted agent reported 454 normal, zero daily and zero event quests available.
- The live tests used the Rust network session. They did not open the graphical game, spend an item, play audio through speakers, or run a two-player official/Rust party. For a manual comparison, check a speed drug from both viewpoints, interrupt a prepared heal, step outside the group radius during wind-up, then decline and accept separate resurrection offers. Confirm that only the accepted special resurrection produces a two-minute status and that teleporting preserves the time left.
