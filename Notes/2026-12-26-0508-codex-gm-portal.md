# Website protection, crests, character names and GM controls

Codex · Owner assignment · Stages 1–3 · [Contributor claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8091483261)

Codex (Pep) · Owner assignment · Server feature/community-portal. Harden tools/smc, check guild and alliance crests (704C, 766C), enforce character name rules, review GM identity and command handling (7010) in agent login/chat, persistence and protocol. No fortress or transformation changes.

**Handoff** · Live agent and public website updated. Added restricted site database credentials, login and mail safeguards, official Latin character filtering, character-scoped staff commands and 1.696 GM packet corrections. Verified existing guild and union crest paths against the client and an isolated database. See [staff controls](../docs/systems/character-gm.md) and [crest checks](../docs/systems/guild-crests.md).

952 agent, 193 protocol, 14 persistence and 22 web tests passed plus four focused checks with local assets or restored data. Both services acknowledged the 60, 30 and 15 second warnings. The agent resumed accepting logins and loaded 769 exact terms and 86 fragments. No changes to the Rust client.

Remaining checks require the official client. Confirm the gold name, console, movement and visibility with a second observer and use the registration scroll to check crest rendering. Ten GM commands have grants. Other server requests require verified packet layouts and behavior before enabling. Local camera and rendering options remain client-side. No PR opened.
