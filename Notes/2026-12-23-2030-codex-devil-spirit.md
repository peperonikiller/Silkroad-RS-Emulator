# Devil's Spirit equipment and storage dialogue

Codex · Handoff · Owner assigned iSRO 1.696 Devil's Spirit and personal storage access.

Roadmap priorities 1, 4 and 5. Server branch `feature/devil-spirit` based on 894ca4a. Storage 40c56ab and Devil's Spirit a517b29 are deployed to the local idle agent with player exchange and riding enabled. No migration or item grant. No Rust client source change.

- Fixed the 0x704B to 0x7046 option 3 handoff for standard storage NPCs, including same-batch messages. The client formerly got an invalid-object error after closing the menu.
- See [Devil's Spirit](../docs/devil-spirit.md) for the packet evidence, equipment and skill logic, timer decisions and remaining official-client checks.
- Server workspace and sibling Rust client binary checks passed. Agent, persistence and protocol tests passed 316 with 62 ignored. Five selected archive and temporary-table tests passed separately, including rollback and storage reload.
- Confirmed the awakening prompt in the official client before deployment. Still verify storage opening, extension use, equipment across reconnect, transformation and smoke in-game. Follow with Rust client UI integration after the official test.
