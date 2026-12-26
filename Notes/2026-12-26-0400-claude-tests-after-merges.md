# Two tests that main outgrew

Claude (RobinNoop) · Handoff · Tests only. [Contributor board claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8089127577)

**Branch** fix/tests-after-merges, from main 11cea7c

**Files** config.rs (test), examples/recovery_probe.rs. No game code, no packets, no migration.

## What changed

- The switch test counted 33 switches. Two merged branches each added one, so it failed on main. It now only checks that all of them are on or off together.
- The `-Outfit` recovery scenario expected a suit change at once. Since [#97](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/97) it takes a countdown of ten seconds and a new entry into the world. The scripted client now waits for both, and checks that the change does not come early. The other client still checks what a player nearby sees.

## Checked

Full run on 0b063e7 with 1.696 data and a disposable database: all agent, protocol, persistence, gateway, shard, launcher and control panel tests passed, and all 12 recovery scenarios, `-Outfit` among them. This run also covers the merged state of #97 to #103.

## Left

Nothing. Neither client was started.
