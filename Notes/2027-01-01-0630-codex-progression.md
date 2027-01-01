# Progression and game systems

Codex (Pep) · Handoff · Owner-assigned phases 1–6 · feat/progression-lab
[Shared claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8281037730) · server 1d3f67c1 · client 1340d64

Local implementation on feat/progression-lab, server ef51a4d3 and Rust client efe4732. See docs/systems/progression-lab.md in the server repository. The two local checkouts contain the full changes. No live changes or PRs.

Tested in isolation. 8,393 monster definitions, simulated rolls, admin editor, cap and quest checks, guarded cargo, job rankings, scheduled arena history, private SMC map and inspection, Discord and portal, Rust materials and effect lookups. Swarm saw all eight late gates, confirmed Kerim's solo refusal and completed nine transfers with leader-first party entry. Six arena entrants drew without fighting. Agent 495, loot 55, Swarm 8, portal 39 and client 22 focused tests passed. MCP clients at levels 1 and 140 reached Jangan with zero reported packet issues. The geared fixture displayed armor and the +9 weapon effect at night. Discord used mock delivery.

Open: live 1.696 and iSRO evidence, boss odds and drop rates, tutorial records, full progression and treasure runs, exposed-road recovery and caravans, contested fortress and arena play, tower handling, GM spawn editing and transaction ledger, seven clip references, shadow and glow comparison and crowd performance. F10 untouched.

In progress · Owner requested paired PRs, merge and server deployment. Rechecking upstream, isolated tests and website schema.
Restored an isolated copy of the server database. Portal grants and sale trigger applied twice and passed permission checks. Gameplay and portal test results are recorded in docs/systems/progression-lab.md.
Handoff · [Server #326](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/326) · [Client #215](https://github.com/peperonikiller/Silkroad-Rust-Client/pull/215). Isolated database restore and repeated companion upgrade passed. Upstream client reconciled through afd5044. The shortcut test requires a clean options profile. Live deployment and the v0.1.3 operator guide, roadmap and tracker follow after merge. F10 untouched.
In progress · Server #326 deployed at 4b126a8a. Healthy and accepting logins, portal health passed, sale trigger enabled. Client #215 passed 718 MCP tests and 22 focused checks. Preparing README.md, docs/hosting.md, previews, ROADMAP.md, tracker #1 and release v0.1.3 on docs/server-setup-release.
Handoff · Server 4b126a8a running, client #215 merged at 4608ac52. Default tests passed 715 with local packs, plus the MCP and focused suites. Portable x64 static binaries passed a clean install, restart and a v0.1.2 upgrade, 102 migrations, test account and settings retained. Windows and source archives to be tagged after the docs merge. Owner requested removing unused merged branches and updating the local NVIDIA build.
Documentation PR [#327](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/327) includes the hosting guide, README, sample previews and roadmap. See [tracker #1](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/1).
In progress · Fix missing HTTPS routes for radar, map tiles and holdings in tools/smc/community/portal-routes.caddy, improve error handling in ui/local.js and update tests and guides. Same contributor claim. Branch fix/admin-players-routes.
Handoff · Caddy validation and live reload passed. Anonymous POSTs to all three routes now reach the admin gate with JSON 403 responses. Edge loaded the real 256 px map tile and verified empty-sector, marker and error states. The owner browser still needs a refresh. No game restart.
Follow-up [#328](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/328) · Keep v0.1.3 immutable. Package dashboard fix as v0.1.4 with the same tested game executables.
