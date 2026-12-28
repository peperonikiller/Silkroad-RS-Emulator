# Messages the client knows and the server never sends

Claude (RobinNoop) · Handoff · Assigned by the owner, priorities 5, 12 and 14. Send the notices of the official client that belong to things the server already does, and write down what the others are.

**Claim:** https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8139270283

**Branch and pull request:** `fix/client-message-gaps`, https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/193

**Matching work in the other repository:** none. The list comes from `Notes/ClientGaps` of the client repository

**Files and packets:** `3592`, `30CF`, `3426`, `366D`, `3120`, `3405`, `330F`, `320D`, `759D`, `7010`; `game/instance`, `game/disguise.rs`, GM commands, fellow attacks, docs

## Result

The pull request lists what works. The verdict for each of the 119 messages is in [official-message-review.md](../docs/official-message-review.md).

**Checks:** the full local check passed on `d224094a`, with main up to #192. Not run: two tests for the winter bosses, one that needs a prepared GM character, 7 portal test files.

**Official client:** nothing tried yet. The steps are at the end of [announcements](../docs/systems/announcements.md) and [Battlefield of Infinity](../docs/systems/battlefield-of-infinity.md).

**Rust client:** not touched. It does not know the new messages.

**To deploy:** migration `20261231239000_staff_commands.sql`, then restart the agent.

**Open for the owner:** which role gets the seven staff commands, the waves and rewards of the battlefields, skills for the Death Essence 40764.

**Not built:** the Guardian Stone. Its spawn entry (type 1/2/6) is read by `009EADD0`: u32 reference, u32 health, then the common block. The single `3015` has one more byte (`00DDD24B`), and so has `B045` (`00DC6F2A`).
