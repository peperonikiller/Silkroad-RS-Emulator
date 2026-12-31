# Comparing the requests of two clients

The Rust client should ask the server for the same things as the official 1.696 client. This compares both by recording them on a local server while they play the same scene.

## Record

Set `SILKROAD_PACKET_RECORD` to an empty folder before starting the agent and gateway. Each connection from this machine writes one `.jsonl` file there, with one line per message: milliseconds since the connection opened, direction, ID, length and contents. The variable is off by default and connections from other machines are never recorded.

Sign-in messages, chat, letters, guild and academy notices, item lock codes and the web mall keep only their ID and length. Character names stay in the recording, so keep the files local and out of Git.

1. Restore the same character state for every take: place, bag, health, quests.
2. Sign in, stand still for 15 seconds, play the scene, leave through the game menu. Do only what the scene says.
3. Move the new files to `<client>/<scene>/<take>/`.

The scene named `login` compares the sign-in. In every other scene the first ten seconds after entering the world are left out.

Record at least two takes with the official client. What differs between them is chance and is not reported.

## Compare

```powershell
python tools/compare_requests.py recordings/official recordings/rust
```

| Line | Meaning |
|---|---|
| missing | The official client sends it in every take, the other client never |
| sometimes | Only in some official takes, never in the other client |
| extra | Only the other client sends it |
| contents | First byte or length that the official client did not use in this scene. Names and object IDs are left out |
| count | More or fewer than in any official take. Not checked for paced messages such as movement |
| order | Two requests are first sent the other way round |

The end lists the [215 official requests](official-request-triage.md) that no scene has covered yet. The same ID, first byte and length can still carry a wrong value, so read the contents of a new feature in the recordings as well. A difference is a lead, not proof of a fault: compare it with the reply and with what the player sees.
