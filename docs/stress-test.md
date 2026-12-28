# Stress test

`tools/recovery/Test-Stress1696.ps1` starts its own PostgreSQL, agent and gateway on free ports of 127.0.0.1, plays against them with scripted 1.696 peers, and stops them again. It refuses the ports of a normal local server and never touches its database. It looks for crashes, hangs, sessions that stay behind, and lost or doubled gold and items.

It needs debug builds, the client data of 1.696, and `initdb` and `pg_ctl` in `PATH`:

```powershell
cargo build --locked -p silkroad-agent -p silkroad-gateway --bins --examples
tools/recovery/Test-Stress1696.ps1 -AssetDirectory D:/Local-Client
tools/recovery/Test-Stress1696.ps1 -AssetDirectory D:/Local-Client -Players 100 -Seconds 300 -Seed 7
```

`-Seconds` is shared by the phases. The setup takes about half a minute more.

| Phase | What happens |
| --- | --- |
| `crowd` | All players walk, chat, attack, move, drop and use items, and ask each other for parties and trades. |
| `lines` | Players lose the connection during sign-in, loading, a trade, a storage move, a return scroll, death, a gate and a pickup, then sign in again at once. Also two sign-ins of one account at the same time. |
| `hostile` | Up to 12 players send every request that the agent reads, with random fields, wrong IDs, extreme numbers, damaged and unknown bodies, and floods. Their bags hold random items of the game. |
| `gateway` | The same against the gateway, and random bytes to both ports before a handshake. |
| `floods` | Not in a normal run, and longer than `-Seconds`. Repeats every request 400 times and lists the slowest. |
| `delays` | Not in a normal run, about 3 minutes. Sends 12 bodies of a request at a time from three places, and names any that delays the answer by more than 0.3 s. |
| `social` | Not in a normal run, about three minutes, see below. |
| `replay` | Sends the packets of a file, see below. |

Run some of them with `-Phases crowd,lines`.

## Parties, guilds and academies

```powershell
tools/recovery/Test-Stress1696.ps1 -AssetDirectory D:/Local-Client -Phases social
```

Up to 19 characters play these from the beginning to the end, all at the same time. A group fails after 170 seconds, and the run ends itself if it is stuck:

- **Party:** two members hunt until both got a shared item and gold. Weak monsters drop coins instead of gold in `configs/loot`, so the test uses a copy of these files in which they drop both.
- **Union:** two parties of two join, see each other move, and part.
- **Trade:** the setting that refuses trades, a player who is lost after the confirmation, and one who is lost at the approval. The gold in the database must be right both times.
- **Guild:** founding, invitations, rights, roles, title, notice, storage with two members, crest, alliance with chat and letters, recall, war with one kill until the end, new master, expulsion.
- **Vote:** a master who was away for 46 days is replaced. This takes the ten minutes of the real rule and only runs with `$env:SR_STRESS_GROUPS = 'vote'`. The same variable selects other groups: `party,union,trade,guild,academy`.
- **Academy:** founding, two members, graduation, honor points and the ranking.

The test sets levels, guild levels, dates and evaluation points in its own database, because they take days to earn. It compares each answer with `examples/stress_probe/layout.rs`. This file repeats what the client reads, apart from the types of the server. `LAYOUTS never seen` lists the messages that no part of the test caused.

## Results

The last lines say `PASS` or `FAIL`. Each `PROBLEM` line names what went wrong and how often. `LEDGER` compares the gold, the arrows and one marked sword per player in the database before and after a phase. A sword that nobody picked up stays on the ground, so a `GONE` line shows the last database changes of each missing one, and `LOST` means that more are missing than fell. `hostile` may spend or earn gold, so only negative gold and doubled swords count there. `LATENCY of a bystander` is the answer time for a player who stands apart, so it shows whether the game loop stalls for everyone.

The script prints the folder with the logs, below `target/stress-1696/`. It counts panics, and groups the warnings of both logs. Many warnings about unreadable packets are normal, because the test sends them.

Run it on a quiet machine. The peers and the server share the processor, so other builds make every answer slower.

## Repeat a finding

The seed decides the random choices of the test, but not the timing or the IDs of the world, so the same seed gives a similar run and not the same one. If the agent dies, the last 400 packets of every hostile player are written to `trail-*.txt` in that folder. Send one of these files again, and shorten it until only the cause is left:

```powershell
tools/recovery/Test-Stress1696.ps1 -AssetDirectory D:/Local-Client -Phases replay -Replay trail-3.txt
```

Every line is an opcode and the body in hex. `7104 00 x400` sends a packet 400 times and prints how long the agent needed for them.

## Not covered

The peers cannot see what the official client would show. Monsters, quests, fortress wars and arenas only get random requests, not a complete play through. Several agents in one cluster are not tested.
