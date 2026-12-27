# Trade transport logout

Codex (Marsh) | Blocked | Priority 10, stages 1-3
[PR #153](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/153) | [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8115452090)

Server only, branch `fix/trade-logout-drops`. The owner observed that
logging out with a loaded animal transferred the goods to the next summon.
Completed logout and connection loss now dismiss the active transport and
drop the committed stacks at its position after queued account writes.
Manual dismissal and sealed Trader Sack shipments retain their existing rules.
I found no confirmation that a disconnect fails a sealed delivery.

Workspace check passed. Agent, protocol and persistence tests passed (1,344
passed, 265 ignored). Two additional local agent tests passed using the
installed 1.701 media and temporary tables on the shared PostgreSQL database.
Two disconnects against stale cargo dropped 7 and 40 units exactly once,
cleared summoned and left zero rows. Called bags remained owner-local and
empty after reload. No migration. Deploy and restart the agent to activate.

Follow-up limits pickup to the purchasing Hunter or a Thief. The stack key
persists the buyer ID across theft and further drops. Untagged legacy cargo
uses its carrier at first loss. Workspace check, 1,345 default tests and
three extra tests (logout, called bag reload, Jangan skill purchases) passed
with local 1.706 media and the shared database. Both clients launched via
Rusty Multi-client. Awaiting manual sign-in for the two-player check.
Try a different Hunter (deny), a Thief (allow), and the buyer (allow). Load a transport and cancel logout,
then finish logout. An eligible observer should see the animal disappear and
be able to collect each stack with a transport. Reconnect and summon again
to check for an empty bag. Ground drops remain transient across shutdowns.
Rust client out of scope.
