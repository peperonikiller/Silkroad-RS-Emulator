# Party invitations, proximity and monster health

Roadmap priority 8. For party map pins and the travel list see [Party guide](party-guide.md).

## Official iSRO 1.696 observations

Addresses below refer to the local test executable (SHA-256 prefix 52118AAF0758). Other builds can differ.

- With another player selected, P → Invite sent settings 4 without opening Set. The client calls the two individual modes **Free-For-All**. The settings byte combines XP Auto Share (1), Item Auto Share (2) and member invitations (4). The create path at D463E0 sends 7060 with settings. D468F0 sends 7062 with just the target. For a first invite without settings the server defaults to 4. A formed party keeps its own settings.
- The 3065 roster and 3864 position updates (mask 20 hex) use DB5E50. The member carries a region, X, height, Z and a 32-bit world ID. The client reads the first and third axes for map distance at C2D850. C2DAC2 checks the full login world ID before the built-in distance check. For the ordinary world this ID is 0x00010001. Sending 1 caused empty blue party portraits even across a few metres.
- The target panel splits party status from rank at 9E88E3. CE2495 chooses the rank multiplier and CE2DBB applies the party factor. A fresh party normal, champion, giant or elite has respectively 10, 20, 200 or 40 times base HP. Current and maximum health start equal.

## The own ID, leader and join request

Read from the client, fixed after a test with two clients on 25 December 2026.

- `3013` tells the client its own ID (`009F7AFD`, returned by `009F4FD0`). The client calls it JID. `3864` type 9 makes a player the leader if the new leader's ID equals it (`00712F40`). Only then the Banish button appears (`00F3B459`) and Appoint works (`00F38080`). The founder of a party is compared with the ID in `B060` or `B067` instead.
- The server names party members by their unique ID, so `3013` carries the unique ID as well. It used to carry the account number.
- The owner of a drop (`00D38280`, `0075BA40`) and the fallen player of a survival match (`00E0CC5E`) are compared with the same value. Drops therefore name the unique ID of a player who may take them.
- `706D` to the client has one byte before the member. The window shows the guild of the applicant only if it is 0 (`00C09127`). The server sends 1 and no guild for a player in a job outfit. The meaning of the byte is inferred from this effect.

## Server policy

- Shared XP and skill experience use **75 metres inclusive** from the contributing member, within the same world and instance. Members must be alive and loaded to receive rewards. Contributions with identical eligible member lists are pooled. Shared item rotation measures from the picker or the pet owner.
- The stock client has a wider distance cutoff. For XP sharing, the server sends world ID zero for a distant member to that viewer only. It preserves coordinates, updates both sides when either player moves and restores the real ID on re-entry. This is a display convention. The server checks actual positions for rewards.
- Natural party variants require two living, loaded members of the same XP-sharing party within 75 metres of one another and of the rolled spawn point. Level 1–10 monsters stay ordinary. The existing 10% chance applies to eligible untagged monsters. The rule applies on spawn, so leaving a party does not remove existing monsters. Explicit scripted spawns are separate.

## Regression checks

1. Select a player after login, press P and Invite. Decline, choose XP Auto Share, invite again and accept. Check portraits on both screens.
2. Move only one member across 75 metres, then return. Check both stationary and moving views. Unit checks cover 75.0 and 75.1 metres, separate instances, all eight settings and rank health.
3. Compare fresh level 11+ nest spawns solo, in distribution and in a nearby XP-sharing pair. Check the target health bar before damage. Compare XP and SP from identical kills on each side of the boundary. For shared items, have a single picker collect two eligible drops and verify both inventories after reconnecting.

## Outdoor verification on iSRO 1.696

In Grassland, a level 64 and a level 110 character used XP Auto Share and individual items. A GM summoned two level 14 party Tigers one at a time. The two clients selected the same untouched second Tiger. Both displayed General (Party) with a full bar, and both server selections reported 5,090 HP (509 base). Each character killed one Tiger.

The first kill gave the non-attacking level 110 character 619 skill XP on screen. For the second kill the saved deltas were 619 skill XP each and 33 character XP for the non-attacking level 64 character. The capped character gained no character XP. Compare skill points and the remainder together, as each 400 skill XP converts to a skill point.

A GM summon bypasses the natural spawn roll. To sample it separately, run `cargo test -p silkroad-agent --bin silkroad-agent sample_natural_party_spawns -- --ignored --nocapture`. The test calls the regular spawning function with untagged monsters and checks 10,000 rolls per scenario.

## Bonus experience

A party that shares experience gains more from each monster, as the tips of the client say (`SRO_MSGTIP_116` to `119`): 20 percent for every member after the first who is in range, and 30, 60 or 90 percent for a monster 5, 7 or 9 levels above the member. The percentages are added up. Then the experience is divided. In a party of eight each member gets 30 percent of what one player alone would get, before the bonus for strong monsters.

That the level counts from each member, and that the percentages add up, are local choices. The tips name neither.

## Walking into buff range

A targeted timed buff or support link (`7074`) can start an approach to another party member. The target must be within the normal party range of 75 metres and the path must be clear. For example, Force Blessing Lv 1 reaches 15 metres. At 25 metres the caster walks closer and then tries that cast once.

The approach follows the target's current position. Losing the target, leaving the party or moving beyond party range ends the approach. The ordinary cast checks still apply on arrival and at release. Walking alone costs no HP or MP and starts no cooldown. This is a server rule requested by the owner.
