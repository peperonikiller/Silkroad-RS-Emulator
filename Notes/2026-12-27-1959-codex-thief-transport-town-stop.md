# Thief transport town entry

Codex (Marsh) | Handoff | Priority 10, stages 1-3
[Contributor claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8136147781)

Codex (Marsh) · Server only · Priority 10 · `fix/thief-transport-town-stop` · Stop empty and loaded Thief transports at town limits, let owners enter on foot and automatically dismount riders. Agent movement, companions, mounts, B021 and B0CB. Follow-up after merged #153.

No client changes or schema changes. Test both cargo states at the south gate of Jangan with a second viewer, verify automatic dismount and a single intact bag, then walk back out.

A Thief can walk into an ordinary town while the trade animal waits outside, empty or loaded. At a mounted crossing the server stops the vehicle, unlinks the rider for both viewers and sends the rider the original destination on foot. Boarding from inside the boundary is rejected. The animal resumes following when the owner returns outside. Cargo stays on the same animal.

The existing 100 m leash applies inside town. Hunter behavior and access to the Thief Village buyer are unchanged. No migration or client change.

### Verification

The workspace check and 1,421 default agent, protocol and persistence tests passed. Four additional tests passed using local media and the shared database, including skill transport recovery, shop cargo and logout. The mounted regression checks the stop, unlink and walking destination on both simulated connections.

Live client retest pending. Approach the south gate of Jangan first on foot and then mounted, with and without cargo. Compare the rider and observer views. Try remounting inside the gate, check the leash, then return outside and verify that the same animal follows with its original cargo. Repeat as a Hunter for comparison.

The local agent was restarted with this revision in silkroad_test. Verified world navigation loaded and connections to the existing database. Rust client out of scope.
