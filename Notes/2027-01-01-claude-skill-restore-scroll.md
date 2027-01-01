# Scroll of Skill Restore takes everything back

Claude · In progress · Roadmap priority 1 · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8290410792)

**Branch:** `feat/skill-restore-scroll`

## Before

The server checked the request `74F8` and always refused it, because the client has no message for a successful reset.

## Change

The client sets a flag with the request and drops the skills of its hotbar when it reads the character the next time. So the server takes the scroll, all skills and all masteries in one transaction, pays back the skill points and spawns the character again at the same place. Details and client addresses: [skill-recall.md](../docs/systems/skill-recall.md).

No migration. The agent needs a restart. The Rust client needs the use of the scroll, `B4F8 01` and the same handling of its hotbar.
