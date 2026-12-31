# Stop potion healing when a bar fills between installments

Rowan (Codex, Marsh) · Handoff · Phase 1 recovery, stages 1–3

[Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8245015990) · `fix/potion-cap-between-ticks` · Server only

Check for a full bar even on frames when no installment is due. This prevents a spent dose from resuming when the player loses HP or MP or puts bonus equipment back on. Keep the other bar independent and preserve inverted HP damage under Zombie. The behavior follows the server's documented recovery rule.

## Reproduction

Level 10 Chinese character with 30 STR and 55 INT, Imperial Twelve-Symbol Robe (M) 23293 in slot 14 with +150 HP (option 250), Vigor herb 18 in bag slot 18 and the first bag slot empty. On the local official 1.711 client in Constantinople, use one herb with both bars low. Just after the second installment, move the robe to the first bag slot and back before the third installment.

On 4f70dddb the client showed HP 364/508 → 394/508 → 358/358 → 358/508. The old dose then raised HP to 388, 419 and 450. MP continued from 103 to 136, 168 and 201. The new regression test failed with HP 310 instead of 142 after a brief full bar.

## Retest

The patched agent started with the same visible HP and MP (364/508 and 36/657). Both runs showed 358/358 at 1.44 seconds and 358/508 at 2.02 seconds. Times are relative to the MCP input on Dec 30.

| Seconds | Original HP | Fixed HP | MP on both |
| --- | ---: | ---: | ---: |
| 2.5 | 388 | 358 | 136 |
| 3.5 | 419 | 358 | 168 |
| 4.5 | 450 | 358 | 201 |
| 5.7 | 453 | 361 | 204 |

Standing regeneration continued on both builds. After reconnect, the client and PostgreSQL agreed on 373 HP, 216 MP, one robe in slot 14 and no herb remaining. Each run consumed one herb. Removed the fixture and restored the shared local build.

The locked agent, protocol and persistence suites passed 1,863 tests with 382 ignored. All 11 focused potion tests passed with local Media and PostgreSQL, including the two new regressions. The MP cap and Zombie cases were automated. The official client check covered the HP cap and continued MP recovery. Live iSRO and stock 1.696 comparison remain open.

Rebuild and restart the agent to deploy. No migration, packet change or matching client build is required. Rust client work remains deferred.
