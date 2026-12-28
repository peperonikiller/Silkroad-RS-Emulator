# Stealth, invisibility and detection

A rogue in stealth and a wizard who is invisible disappear for everybody who cannot find them. The original server probably sent hidden players to every client and let the client hide them: the client has all the rules for it. This server applies the same rules itself and does not send a player to somebody who may not see them. The code is in `silkroad-agent/src/game/stealth.rs`.

Three official clients confirmed hiding, walking, chat, a weak and a strong potion, the view of the party, an attack that ends hiding and a monster that loses its target (2026-12-25).

## Skills and items

| Source | Parameter | Data |
| --- | --- | --- |
| Rogue, Stealth | `hide 1 <level> 50` | Level 3 to 14, 60 or 120 s, pause 20 s |
| Wizard, Invisible | `hide 2 <level> 50` | Level 3 to 14, 60 to 236 s, pause 10 s, only the caster |
| Wizard, Crystal Invisible | `hide 2 <level> 50`, party | Level 8 to 14, 30 s, pause 120 s, up to eight members within 20 m |
| Socket stones | `hide 2 <level> 50` | Level 13 to 16, 10 to 60 s, pause 300 s |
| Rogue, Destealth | `dtt 5 <level>` | The rogue finds stealth, 60 s, within 10 or 15 m |
| Potions 10372 to 10375 and 41005 | `dtt 7 <level>` | The user finds both kinds up to level 3, 6, 9, 12 and 15, 15 s, within 10 m |
| Warrior and fire Descry | `dttp 5 <level>` | Marks players around the caster against stealth, 120 s |
| Fire Detect, wizard Detect | `dttp 6 <level>` | The same against invisibility, 120 s or 10 to 15 s. The wizard marks at most five |

The first number of each parameter is a set of bits: 1 stealth, 2 invisible, 4 traps. For traps see "Traps and fields" in [skill-parity](../skill-parity.md).

## Who sees a hidden player

| Rule | How sure |
| --- | --- |
| The player and the own party | Read (`009F6420`, `0070FFD0` called from `009E61F0`) |
| A viewer with `dtt` of this kind, a level that is not lower, and close enough | Read (`009DBCE0`, `009E61F0`) |
| Everybody close enough to a player who carries a `dttp` mark of this kind and a level that is not lower | Read (`009DBEB0`, `009E61F0`) |
| Hidden in both ways: both have to be found | Local choice. In the client the last kind decides |
| A game master gets no exception | Read: the client has none for them |

The client also accepts the names of a second list (`00710390`). What that list is, is unknown. This server ignores it.

A viewer who loses sight gets the ordinary despawn and nothing more about this player: no movement, buffs, health, chat line or cast. A viewer who gains sight gets an ordinary spawn message with body state 6 or 7 and the buff that hides. The client needs both to draw the player half transparent (`009DC180`). `30BF` carries the body state to those who still see the player.

Players aim only at what they see. Selecting, following, attacking, healing, cursing or inviting a hidden player gets the answer for an ID that does not exist. Area skills skip players that the attacker does not see. A cast or hit on a hidden player is not sent to others who do not see the target. Pets and mounts already follow the visibility of their owner. Messages to party members, such as positions on the map, do not change.

Monsters never detect anybody. They drop a target that hides and do not choose it.

## What ends hiding

| Ending | How sure |
| --- | --- |
| Time. The passive `STDU` adds milliseconds, and B0BD names them for the icon | Read |
| An attack or another skill, for all kinds. An attack of the own [fellow pet](fellow-pets.md) counts too (local choice), one of an attack pet does not | Read for the wizard. Inferred for the rogue, whose skills carry the same `skc 12 10 0` |
| Moving, only for Invisible | Read in its text. Its data does not differ from the others |
| A direct or area hit that costs health. Blocked hits, damage over time and damage that a link moves to a hidden guard do not count | Local choice |
| Mount, open stall, running trade, trade transport, berserk | Local choice. The skill is also refused in these states, before it costs anything |
| Return scroll, reverse scroll, flower. Potions do not end it | Local choice |
| Teleport and gate | Local choice |
| Death, cancelling the buff, logout | Follows from how buffs work here |

A hidden warrior still takes the damage of a link, also from an attacker who does not see the warrior. Monsters go for the other side of Protect meanwhile. A bard can hide and play on: songs stay, a dance ends. All of this is a local choice.

Casting a hiding skill also stops a running attack, because its next swing would end hiding at once. A party member under Crystal Invisible who keeps attacking shows themselves again.

A trader cannot hide with a transport, so robbers can always see whom the goods belong to. A job outfit alone does not prevent hiding.

An attack ends hiding before its first message, so everybody near sees who attacks.

## Speed

The texts say that hidden players are slower, without a number. The third number of `hide` is always 50 and the client does not print it. The server takes it as 50% less speed (inferred). The passive `STSP` takes 10 to 50 points off that, its increase in speed is read.

## Hits around the moment of hiding

The server books the damage of a monster when its swing starts and sends it at once. The client ties the new health to the blow that is still running (`010530A0`, called for `3057` from `00DD4E00`) and probably shows it at the impact. A player who hides in between keeps the hit and stays hidden, although it looks as if they were hit while hidden. A hit that is booked after hiding began does reveal them.

One such case was seen: the health fell about 0.9 s after the magic points for Stealth, which takes 0.14 s to cast. That this was a swing from before is inferred, because the server log does not name hits of monsters.

## Buffs and spawn messages

The spawn message lists the buffs of a character with their tokens. The client makes a new icon for every `B0BD` and does not check whether it knows the token (`00DCDA90`, `010535D0`). A second message for the same token leaves the first icon without an owner: `B072` ends only the second one. When the client later removes the character, it takes the token out of its list a second time and damages its memory (`01053910`, read, not reproduced). A `B072` for an unknown token does nothing.

So each client gets each token once. If a buff starts in the frame of a spawn message, only the spawn message names it. This concerns every buff and every viewer who walks into sight, not only stealth. The same holds for the own buffs, which a player gets as a list after loading. The rule is in `sync/system.rs`, `announced`.

## Detection

Marks do no damage and need no free PvP. They skip the caster and the party, cannot be cancelled by the player who carries them, and a weaker mark does not replace a stronger one (local choice).

A potion is used up only when it works. It is refused, and kept, while a better detection is active, when the player is dead or during a town return. Item 41311 works only in the Survival Arena according to its text and stays refused.

## Not built

- `skc` on hiding skills and stones (`12 10 0`). Its use for songs, dances and transformations is known, for hiding it is not.

## Cost

Every frame looks at each pair of players that can be in reach, as before. The extra check runs only for hidden players. In a debug build with 200 players in one place a whole test frame took about 9 ms with nobody hidden, 2 ms with everybody hidden and 10 to 12 ms with everybody hidden and everybody detecting (measured on a busy machine).

## Checking it with two official clients

1. Put a rogue and another character next to each other in a field, not in one party. The rogue uses Stealth. The rogue becomes half transparent and slower on the own screen and disappears on the other one.
2. The rogue walks around and writes in the open chat. The other client shows nothing.
3. The other character uses a detection potion of at least the same level and stands within 10 m. The rogue appears half transparent, and disappears again after 15 seconds or when they are more than 10 m apart.
4. Repeat with a potion below the stealth level. The rogue stays away.
5. The rogue attacks a monster. The rogue appears at once and the attack is visible.
6. Form a party and repeat step 1. The rogue stays visible, half transparent.
7. The rogue hides while a monster attacks. The monster turns away.
8. Repeat step 1 with the wizard skill Invisible. The first step ends it.
9. The rogue sprints out of stealth. The other client shows the sprint icon once, and it goes away after 15 seconds.
