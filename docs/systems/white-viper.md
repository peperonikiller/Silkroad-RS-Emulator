# The end of the White Viper story

Switch: `quest-fights` under `[game.systems]`, on by default. Quests 304 to 312 end the story of Leebaek, ShinMoo and WalYoung (levels 98 to 100). Four of them play in a copy of the fifth tomb level (region 32771). The scenes for one player are in `silkroad-agent/src/game/instance/scene.rs`, the last fight is one of the [fights of a party](quest-fights.md).

| Quest | What to do | Where it ends |
| --- | --- | --- |
| 304 In Search of the White Viper | Leebaek sends the player to the Flame Sprite. ShinMoo speaks, then attacks. The duel ends with a victory or a defeat | Leebaek |
| 305 To Hotan | Bring a package to Mamoje, return with his two items | Leebaek |
| 306 Tears of the Tomb Snake | 100 tears from Tomb Snakes (14820, fourth level) | Leebaek |
| 307 To Flame Sprite 1 | Leebaek opens the way. Give the letter to ShinMoo there | ShinMoo |
| 308 To Flame Sprite 2 | ShinMoo gives it. Flee with him to the exit to the fourth level | ShinMoo, at the exit |
| 309 The Truth 1 | A conversation | Leebaek |
| 310 The Truth 2 | WalYoung leads the player to the tomb. Bring her from the exit to ShinMoo and listen | WalYoung in the village |
| 311 The Blood of the White Viper | A party defeats ShinMoo, SoSo and BeakYung | WalYoung |
| 312 Neutralize the Poison | Bring the blood | Sochil |

## From the client data

- `gameworlddata.txt`: worlds 19 to 24 and 28 for one player, 25 to 27 for eight, 100 copies each. The tables name no positions in them.
- Every speech, page and notice, the items, the rewards and the levels.
- `CharacterData`: ShinMoo as an enemy (22653, level 100, 46,091,779 HP), as somebody to talk to (23260) and as a companion (22657), WalYoung as a companion (22658), the pursuers of 308 (22655), Tomb Snake Lord (23472), SoSo (22652, 27,655,068 HP) and BeakYung (22654, 183,535,199 HP).
- The texts of 304 say that the player is "bitterly defeated", and the objective is only the way to the Flame Sprite.
- The texts of 307 and 308: who fails has to begin again with "To the Flame Sprite". The warnings 10 and 5 minutes before the end.
- `NpcPos`: the place where ShinMoo (14838) stands in the open tomb, and the gate from the fifth to the fourth level.

**How a companion appears.** 22657 and 22658 have the types 1.2.3.8 and 1.2.3.7. In spawn packets (3015, 3019) such an entry ends, after the usual character part, with the world ID of the owner (u32). There is no name: `009D27D0` returns before it for these two types, and `009D1E90` reads the ID. Only the single 3015 has the spawn event byte behind it. This comes from the program code, and the official client showed both on 28 December 2026. The Rust client does not know this form yet.

**How the client learns that a companion walks.** Through `B021`, like for a monster, and `30D0` for a new speed. The server only passes on such messages from somebody with a `Visibility` of its own. Companions, captured monsters and mercenaries had none, so the client kept them where they had appeared. Only a companion that was already walking when it appeared went to its first goal, because the spawn message names that.

**Legs (local choice).** Whoever follows without a client starts when the player is more than 20 units away, walks up to 10 units behind the player, and gets a new goal when the old one is 10 units off. Without this a companion that keeps pace reaches each goal in the tick in which it starts, and such a step is never sent. This also holds for captured monsters and mercenaries.

## The scenes of the client

Switch: `scenes` under `[game.systems]`, on by default. It also covers the [rituals](test-arena.md#the-scene-of-a-ritual), where the messages are described. The scripts are in `script/q_script` of Media.pk2.

| Script | Length | What it shows | When the server plays it |
| --- | --- | --- | --- |
| `qno_tq_baekryoung_10` | 39 s | The player runs to ShinMoo, who says the lines 5 to 8, attacks and wins. "If you know what is good for you, never return here" | 304, on arrival, in place of the four spoken lines. The duel follows |
| `_13` | 30 s | The player comes to ShinMoo and shows the letter: lines 11, 6, 7, 10 | 307, on arrival, while the letter is not yet handed over |
| `_15` | 202 s | Leebaek, the player and WalYoung behind the house. All pages of the conversation, and how WalYoung asks for help | 309, after "Follow Leebaek" |
| `_16` | 200 s | ShinMoo, WalYoung and the player: the last conversation | 310, at the goal, in place of the spoken lines |
| `_14` | 81 s | Leebaek comes to ShinMoo and the player, and three pursuers die | **Not played** |

**Read:** the contents, the lines and the lengths. The lines give the moment: 13 and 15 have those of the pages in which the quest is handed in, 16 those after the way.

**Script 14.** Its lines are the pages in which ShinMoo gives 308, so it belongs before the escape. But it plays in region 32773 and the copy is in 32771. `S_Teleport` (`009A87D0`) loads any region. At the end, `S_End 1` (`009A63C0`, `009A9C00`) only puts the camera behind the player. The former place comes back only with `S_End 0`. Whether the client shows region 32771 correctly after this scene cannot be read from the program, so the pages tell this part.

**The end of a script** says nothing about its place before or after a fight. The argument of `S_End` only decides about the camera.

**Rules.**

- A scene comes once in each session. After a failure ShinMoo speaks the lines of 304 as without the switch.
- Escape ends a scene, and everything goes on as after its end. Nobody else sees it.
- 304 and 307: whoever dies or leaves during the scene has lost nothing, and Leebaek opens the way again.
- 310: the task counts before the scene begins.
- 309: the last page of the conversation follows the scene, and then the reward. Whoever dies, goes away or loses the connection asks Leebaek again. The other pages are left out, also those of 307 after its scene.
- A scene that cannot play costs only time: the client ignores an unknown name, and the server goes on by its own clock.

## Inferred

- Scene 10 belongs before the duel, because it begins with the greeting. It also shows the defeat. Perhaps the scene was the whole duel in the original, and nobody fought. The server keeps the duel.

- The Flame Sprite is the place of ShinMoo in the open tomb, and "the exit that leads to the 4th level" is that gate.
- The pursuers are 22655. The texts say "Death Hand", and this is the only record of the quest that is left for them.
- The order of the last conversation in 310. The numbers of its speeches do not follow the story.
- `QuestContentsData` names a receiver of 307 that does not exist, Leebaek for 308 and the herbalist for 312. The speeches name ShinMoo and Sochil, and so does the server.

## Local choices

The numbers are constants in `scene.rs`, and in `vault.rs` for quest 311.

- A victory over ShinMoo in 304 counts like a defeat. A death in this duel costs no experience. Leaving, a lost connection and the end of the time do not count, and Leebaek opens the way again.
- 20 minutes for a scene, 4 seconds between two lines, one second more than the length of a client scene, 15 seconds until the way back.
- 308 and 310: two pursuers every 20 seconds, at most six at once. The companion cannot be hurt and appears again next to a player who is too far away. It goes around walls, and it runs at least 10 percent faster than the player, because the client data gives WalYoung a running speed of 20 and ShinMoo one of 55. A player has 50 without a speed potion. A change of its speed is sent as `30D0`. The goal is reached within 200 units.
- A death in 308 or 310 costs experience as usual, and the scene begins again.
- 311 plays in one place, where the client has a world for each of the three. The foes come one after the other, with 60 minutes for all.
- The item of 311 (10579) comes with the third victory. 312 uses the second item of the same name (10580).
- 311 pays the ring that fits the origin of the player.
- Leebaek has the map marker for ShinMoo, because the way leads through him.

## The switch

Without `quest-fights` nobody can take 304, 307, 308, 310 and 311, so the others stay locked behind them. A quest that was already taken stays in the book and can be given up.

## Test with the official client

1. Finish 303 at level 98, take 304 and ask Leebaek for the way. The scene must play and end without a black screen, and Escape must end it. Then ShinMoo attacks. On a second try he speaks four times instead. Lose. After 15 seconds the player is back at Leebaek, alive and with the same experience. Leebaek pays.
2. Leave the duel once by a scroll and once by signing out. Leebaek must open the way again.
3. Play 305 and 306.
4. Take 307, go to ShinMoo, watch the scene, hand over the letter and take 308. ShinMoo must become a companion that walks behind the player. **Look closely at this first appearance of a companion.** Run to the gate to the fourth level. ShinMoo pays there.
5. Fail 308 once. Leebaek must open the way again.
6. Take 309 and follow Leebaek. After the scene his last page must appear, then the reward. Check that he is still selected.
7. Play 310 with WalYoung to the end of the conversation. Watch the scene to its end once, because it is long. With `scenes = false` the lines must make sense in their order.
8. Play 311 with a party. Only one ring may come, for the right origin.
9. Bring the blood to Sochil.
