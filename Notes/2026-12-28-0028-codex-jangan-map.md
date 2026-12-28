# Jangan Cave minimap

Codex (Pep) · Done · Owner-assigned Botting panel investigation. [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8141529849)

Server branch fix/jangan-bot-map, tools/smc/community and tests. Check status polling and map the official dungeon tiles on top of the navigation fallback. No client changes.
Expanded to remote destination selection, floor navigation, and post-loop town gates under game/macro_settings/hunt. Keep existing gate checks and copy isolation.
Include movement in empty training areas, gold reserve, explicit key permission and normal gate validation.
Web chat including whispers and scroll-backed Globals via the existing chat handlers and management API.
Include session XP, kills, successful rare pickups and detached activity tests.

Verified on the branch based on 4ca3b6cc. Agent suite passed 1,304 enabled tests, plus two isolated real data checks for cave centers and routes. Eight web tests passed with a disposable database. Desktop and phone-width checks covered remote Set, stats, chat, and the Vicious Shadows fallback. The exporter uses the local Media and Data packs, with private output under community/dungeon-tiles.

Installed local build 9f6a04a8 and the matching website. The agent was healthy and accepting connections. Verified the map directory and all 2,427 private tiles against the export. A stale chat session and unsigned requests were refused. Offline activity still wakes dungeon spawners. The earlier idle disconnect did not recur. No live player messages or paid trips were used for verification. Special or closed gates can require manual entry. No game client changes.

Included in [PR #189](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/189) with the achievement update. All eight portal tests and both isolated routes passed again.
