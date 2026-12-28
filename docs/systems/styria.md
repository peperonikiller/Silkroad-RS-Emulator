# Styria Clash

## Enable a test match

Enable `jobs`, `job-progress` and `battle-arena` in the agent. Registration is off by default. Add a window to the existing arena section on an isolated shard, outside ordinary Battle Arena hours. Times use the server's local clock (Chicago on Rusty).

```toml
[game.arena]
styria = [{ from = "17:00", to = "18:00" }]
styria-client-rewards = false
```

Use a 40 or 60 minute window. The closing time calls the contestants. The arena allows ten seconds before transfer and one minute to load and organize. Rusty uses a 20 minute fight. A busy manager or an unavailable arena can prevent registration. Avoid overlapping windows.

## Playing

Register alone at the Battle Arena Manager in town at character level 70 or higher, wearing your Hunter or Thief outfit. Dismount, leave cargo behind and keep bag space open. Each side accepts 10–100 players. A short side cancels the match, including if fewer than ten on either side finish loading.

Hunters start red, Thieves blue. You can prepare in your protected camp, but once you leave you must wait for a respawn to go back. The server tracks both totals and the five highest current scorers by public name. Departing players keep their points on the team total and forfeit their rewards.

- Defeat an opponent for 20 points. An attributed enemy cart destruction can score once. Ordinary companion deaths lack a PvP killer event and currently score nothing.
- Open a central chest for 200 points. Chests and jars take five seconds. Moving away, taking damage or dying interrupts the attempt. Only one player can open an object at once.
- An experience jar has a 50% chance to put a Precious Artifact in the opener's bag. Use it to gain 1,000–100,000 Job EXP, subject to ordinary promotion and level limits. At the cap the artifact stays in the bag.
- Every six minutes a monster appears on the trailing side, or one per side on a tie. Only that side can see and fight its monster. A kill gives living teammates Blessing of an Old Comrade for two minutes. It adds 30% damage and absorption, 1,000 HP and MP, and 20% attack and parry ratings.

The 20 metre camp radius, central and side placements, 30 second object cooldown, one chest and one jar at a time, artifact probability and direct bag delivery are Rusty choices.

## Settlement

| Result | Job EXP | Items |
| --- | ---: | --- |
| Win | 92,000 | 5 Black Stones, 1 Sealed Magic Rune and 1 Sealed Reinforcement Rune |
| Loss or draw | 5,040 | 1 Blue Stone |

A draw credits no win. Keep three free slots for a win. The server tries the full item bundle at settlement and skips all items if there is insufficient room. Job EXP still follows the normal career limits. A completed win advances title goals 29–31. Styria pays separately from ordinary daily arena prizes.

With `styria-client-rewards = true`, the 1.696 Job War table instead scales Job EXP by job level, awards faction stones (Hunter blue, Thief black) and grants two stones on a draw. Only winners receive runes.

## Evidence and live checks

1.696 uses menu B045, registration 74D3 and event 34D2. The result reader at 00DF57D0 handles type 5 separately. The notice reader at 00DEF3F0 handles FF 94. The four regions are 31985, 31986, 32241 and 32242. Monster and object references are 40460–40463, blessing skills 34622–34626 and the artifact 40581.

Before rollout test the actual Arena Manager on 1.696. Check opposite-side visibility, one-way exits and respawns, object selection and cancellation, scoreboard colors, timeouts, inventory refresh, title counters and return after a disconnect. The Rust client follows the verified contract in a separate change.
