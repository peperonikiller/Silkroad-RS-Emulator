# Verify the final Honor repair charge

Codex · Handoff · Roadmap priority 1, stages 1–3. Compare the last displayed Honor repair with actual charge use, durability and gold in iSRO 1.696. Fix any discrepancy on the Rust server.

**Branch and pull request** `fix/honor-repair-count` · [Draft #83](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/83) · [Contributor claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8080496033)

**Matching client work** None. Server only.

**Files and packets** silkroad-agent/src/game/inventory.rs, alchemy/stones.rs, tests and docs/npc-merchants.md. NPC repairs 703E and portable hammer 704C. Separate from #79 Repair invalid, #82 resale and client #37.

## Changes

Honor repair limits store one more than the displayed charge count. Allow an ordinary repair when the option is absent. A stored 2 falls to 1 on the final repair. Keep that exhausted option on the weapon and skip it on later repairs, including Repair All and portable hammers. The existing transaction saves the option, wear and wallet together.

## Verification

On server cb3ff4c at Balbardo, a disposable level 95 character had 100,000 gold and three +2 Dame Blades (23388) at 7/78 durability, variance zero. Slot 36 had MATTR_REPAIR 241 stored as 2 (one displayed repair), slot 37 had no option, and slot 38 stored 1 (zero displayed repairs). All other gear was intact. The official 1.696 client quoted 3,179 each for 36 and 37 and blocked 38. The server rejected a single repair of 37 with error 3. Repair All charged the quoted 6,358 but repaired 36 and 38, erased the limit on 38 and left 37 damaged.

On 851d079 in official iSRO 1.696, Repair All left 93,642 gold, restored slots 36 and 37 to 78/78 and left 38 at 7/78. Slot 36 displayed zero left and retained stored 1. Slot 37 remained without the option. Slot 38 retained stored 1. Repeating Repair All and reconnecting preserved these values. On another unrestricted blade, single repair charged 3,179 and restored 78/78. Away from the shop a portable hammer repaired two more blades, one with a single charge and one without a limit. The charge fell to zero, slot 38 remained at 7/78 and the hammer stack fell from three to two. A repeat consumed nothing. After a fresh official launch, both the client and PostgreSQL still showed 90,463 gold, two hammers and the expected durability and limits. The baseline test process hung on exit after disconnecting and was closed. The updated sessions exited normally.

The new regression failed against the previous agent with slots [36, 38] in place of [36, 37]. The locked workspace check passed. Agent, persistence, protocol and data suites passed 917 tests with 125 ignored. All 24 focused tests passed with local 1.696 Media and disposable PostgreSQL, including the mixed quote, insufficient gold, repeat requests, rollback, portable repair and Honor stone replenishment from an exhausted weapon. Rust client outside scope.

## Next

Restart the updated agent. No migration or matched client revision. Independent of #79 and #82. Live coverage is for Dame Blade 23388. Model 19611 has packed test coverage. The existing inventory refresh can show an item gained message during repair. No extra item appeared in PostgreSQL. Applying a repair stone to a weapon with no limit is a separate alchemy case and was not tested live.
