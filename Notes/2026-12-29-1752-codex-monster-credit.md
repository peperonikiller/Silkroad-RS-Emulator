# Monster targeting and kill credit

Codex (Pep) · Handoff · Owner assigned combat 5, server verification · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8203911227)

Branch `fix/monster-damage-credit`, server only. Official 1.696. The first pet attack redirected subsequent swings even when the owner dealt more. Compare actual HP lost for targeting and pool contributions for kill credit. DamageReceiver, damage, status ticks, party membership, companion defence, action areas, movement, visibility, Unique and tests. A Unique waits 30 seconds idle at home before clearing HP and credit, a local default. No new packets or Rust client work.

## Verification

Isolated playtest build on 804a5a3d with the same 17 changed source files as this branch. Passed 1,505 agent tests, 41 gameplay-base tests, plus five separately run official-data tests for attack pets, Fellow combat, pet growth and world startup with systems on and off. New tests cover pet competition, party contribution and reset, simultaneous status damage, handoff, return and leash reset. Installed after warnings. World and agent healthy and accepting. No schema or client changes.

Still needs an official 1.696 in-game walkthrough of monster pursuit, area hits on both bodies, a contested party Unique with player revival and the winner notice.

## Six attackers per target

Owner follow-up. Cap direct monster pursuit per player, combat pet and job transport in movement, damage response and scripted goals. Preserve damage credit, area hits and special trade restrictions. Verified the same seven changed sources on the local deployed baseline (test commit c5b2b1ff). 1,508 tests passed, plus separate official-data startup checks with systems enabled and disabled. Tests cover simultaneous hits, independent owner and pet capacity, passive retry after death, 16 raiders and scripted overflow. Pending official-client walkthrough. Hold this follow-up for the owner's remaining work before merging or deploying. The earlier targeting changes are live, the six-attacker cap is not.
