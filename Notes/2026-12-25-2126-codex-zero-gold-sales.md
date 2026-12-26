# Allow zero-gold sales and final sales of used, empty pets

Codex · Handoff · Roadmap priority 1, stages 1–3. Server only.

**Branch and pull request** `fix/zero-gold-npc-sales` · [Contributor claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8083472357) · [Draft PR #90](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/90)

**Matching client work** None. The Rust client was outside this assignment and was neither changed nor tested.

**Files and packets** Server item data, merchant, inventory, checkout, companions, tests and [merchant documentation](../docs/npc-merchants.md). NPC sale `7034/09`, slot removal `B034/0F` and buyback `7168`.

## Changes

Use the NPC sale flag independently of player exchange. Keep zero as a price, including for bound bag items. Keep the ordinary buyback list and paid repair exceptions. Reject quests and unused pet scrolls. A used, dismissed pickup or attack pet with an empty bag can be sold exactly once without buyback. The same transaction checks the stored pet, saved bag, scroll and gold before removing the pet and scroll.

## Verification

Tested with the official iSRO 1.696 client through Rusty Multi-client on the normal local server and PostgreSQL. Use a disposable character at Weapon Trader Balbardo in Constantinople with 9,832 gold.

- Sell a +2 Lacerta Bronze Staff (10960) at 43/43 and buy it back. Both quotes were zero. The bag and PostgreSQL showed the restored +2 staff at 43 durability.
- Sell two of four bound Beginner's HP potions (24610). The sale created a two-potion buyback entry. After logging out and back in, two remained in the bag with 9,832 gold. Buyback history cleared.
- Try an unused Rabbit Summon Scroll (10366), a used rabbit carrying three potions and quest-class paper (10128, labeled Event Item, 400 gold). Each attempt returned “The selected item is indisposable.” The items, cargo and gold remained intact.
- Sell a dismissed rabbit with an empty bag. The client warns against repurchase and quotes zero. The first server reply used sale index zero and left an incorrect buyback icon. On b5c0f23 the slot removal cleared the scroll with no buyback entry. Selling the last two bound potions for zero then put only those potions in buyback. After reconnecting, both sold slots remained empty in the client and PostgreSQL. The other rabbit retained all three potions and the character had 9,832 gold.

- `cargo check --locked --workspace` passed with warnings.
- `cargo test --locked -p silkroad-agent -p silkroad-protocol -p silkroad-agent-persistence --lib --bins` passed 1,072 tests with 184 ignored.
- `cargo test --locked -p silkroad-agent --bin silkroad-agent -- inventory::merchant inventory::checkout --include-ignored --test-threads=1` passed 53 tests with local PostgreSQL and the official archive.
- `cargo test --locked -p silkroad-data --lib itemdata` passed 17 tests.
- `git diff --check origin/main...HEAD` passed. No SQLx query macros or schema changed.

## Attack pets and prices

A read-only check of the official 1.696 Media archive found 21,529 active item rows. All parsed NPC prices matched the sale permission and resale columns. Grey Wolf (7488) was the only attack scroll with a positive price. The 24 other attack and 69 pickup scrolls had zero resale value. These prices do not override eligibility.

On b5c0f23 with the same local character, summon the Grey Wolf and offer it to Balbardo. The client quoted 350,000 and the server refused the active pet without changing the 9,832 balance. Dismiss it and repeat. Both the wallet and PostgreSQL rose to 359,832. The used, empty White Wolf (10123) then sold for zero. Neither sale created a buyback entry. Three large HP potions (7) sold for 420 total and occupied one buyback slot. After reconnecting, the client and database both showed 360,252 and both wolves were gone. The loaded rabbit retained its three potions.

All 23 merchant tests passed with the official archive, including the new paid and free wolf regression.

## Remaining checks

An initial login on a972a0f ended with the client closing before the shop opened. The agent stayed up. Later logins succeeded with the pet scrolls and quest paper. The original cause is unknown. No migration or client update is required for this change. Restart the agent to deploy.
