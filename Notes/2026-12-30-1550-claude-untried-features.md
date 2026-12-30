# Try merged features that nobody had seen in the official client

Claude (RobinNoop) · Handoff · Owner-assigned. Priority 12. From the shared checklist.

**Branch and pull request:** `fix/untried-features`, https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/260
Claim: https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8234179870

**Matching work in the other repository:** none

**Files and packets:** `game/attack.rs`, `agent/goal.rs`, `agent/system.rs`, `chat/mail.rs`, `skilldata.rs`, `docs/skill-parity.md`, `docs/systems/monster-skills.md`, `docs/personal-mail-1696.md`. No new packets. No migration.

## Changes

- Monsters use all their attacks, with the chances in the skill data. Before, each used only its first one, so ordinary monsters never poisoned, burned, froze or stunned anybody. See [the page](../docs/systems/monster-skills.md).
- Attacks with only a cast time bring their hit at the start (`B070`). Before, a player who kept attacking with a cleric rod, a staff or a crossbow saw no damage numbers, and the health bar of the monster stayed full. The same rule covers most sword and glaive skills. See "Prepared" in [skill-parity.md](../docs/skill-parity.md).
- A letter that arrived before the mailbox was first opened was listed twice. Each letter is now sent once per visit.
- Guild letters stay without a time limit, as the client writes, and the window counts them ("Msg: 0 / 100"). The owner's 30 days of 26 December still hold for all other letters.
- An inbox holds 100 letters instead of 30.
- Letters with an item that nobody took can be deleted. The client asks first and leaves them out unless the player ticks that option.

## Verification

- Full check on `0a5cea28`: 1,971 tests of the normal suite, 384 database and packed tests and the played scenarios pass. Not run on this PC: two winter boss tests, one GM slot test and seven portal test files.
- Official 1.696 client, two players, local server: poison from monsters, its icon, text and cure, the same seen by a player who arrives later, the effect of the medicine for others (`305C`); union: invitation, chat, letter, leaving; letters listed once; character creation, deletion with its seven days, restoring, and the end of the time; guild letters, guild recall, target support, achievements list, statue and first level of the Tomb of Qin-Shi.
- On `df3126d4`: damage numbers and the health bar while a cleric keeps attacking with a rod, a bow skill with only a cast time (976) and a drawn one (952). A guild letter of 60 days stays with "No time limit" and is counted. A letter with an item is deleted only with the option ticked. Tiger Girl: her skills, her tigers, the kill notice on both clients, a chest and an item.
- Not tried: staff and crossbow after the change, and the 56 ranks that have a preparation time but no waiting pose, see skill-parity.md.
- Rust client: not tried.

## Remaining

- The server needs a restart. No migration, no matching client revision.
- A guild window that is open while its guild leaves the union still shows the old union. After reopening it is right. Not changed, because `chat/guild_extras` is being edited in `test/incoming-routes`.
- Monsters still do not use their strengthening and healing skills, and longer cooldowns of monsters are not kept.
