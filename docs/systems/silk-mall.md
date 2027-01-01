# Item Mall and account Silk

The community site sells packages from the server's Media tables. Purchases debit the signed-in website account and deliver to its in-game Item Chest. Normal and Premium Silk are separate account balances. These are game credits only.

## Item Storage Box and Take Log

The agent loads display names from Media at startup. Web Mall rows in the Item Storage Box (0xB557) and Take Log entries (0xB559) use the same name for an item code. Packages that agree on a shop title use that title. Other deliveries, including retired offers, use the underlying item name when available. Event and Web Gacha list rows still use reference IDs. Saved codes, amounts and claim IDs stay intact.

To check both tabs in the official client, compare a pending delivery with an earlier claim of the same item. For example, a premium reverse scroll should read “Reverse Return Scroll” in each. The client may shorten long titles to fit the column.

## Install and test

1. Back up the database and apply the server migrations through `20270101034500_silk_afk.sql`. New community site provisioning installs the wallet functions after that migration. On an existing site, run `tools/smc/community/silk.sql` in a single transaction as the schema owner. Keep the website on the restricted `rusty_website` role.
2. Deploy the matching agent and community site. On startup check the catalog count for this server. The importer matches enabled normal and premium shop tabs to package contents and a single positive price in policy 2 or 2048. It excludes ambiguous prices and unsupported bundles. Review item usability before advertising a release.
3. Use the Silk admin page to credit a test character's account. Choose Normal or Premium Silk for the hourly reward. Set the rate to zero to pause accrual (default). Active time accumulates per account across sessions in the world. Login and character selection do not count. A long gap between samples earns nothing. The rate at completion determines the payout.
   Set **AFK timeout (minutes)** to 1–1440 (default 5) or 0 for the old online-only behavior. With detection enabled, the first gameplay command starts the clock. Moving, chatting, fighting, changing equipment or managing a stall refreshes it. Keepalives, automatic potions and incoming stall sales do not. Time already earned is retained. After the timeout, the next command resumes progress without credit for idle time. This affects neither connections nor stalls nor monthly Supporter grants. Install the agent and portal changes with the migration. Older agents using the two-argument function cannot detect inactivity.
4. Verify a web order on a test account. Check the journal, both balances, chest notification and collection. Duplicate submissions using the same request ID must debit once. Check that a full chest rolls back the debit.

## Native F10

The 1.696 game uses a web shop. Set both `WebMallAddr` and `WebMallAddr2` in the server Media `type.txt` to your own `example.org/community/gameMallGate.asp`. Follow [native launcher updates](launcher-updates.md) and verify the installed entries before enabling F10. Direct game launches can skip updates.

Use Launcher Patcher 1.4.0 and Multi-client 1.3.0 for automatic sign-in. Deploy the agent, website and updated community/silk.sql together. Run the SQL in a transaction after backing up the database. It replaces the gate functions and does not change wallet data. Use a trusted HTTPS certificate and avoid logging queries at every layer. HTTP must never authorize checkout. Old launchers need to be patched again with the game closed.

The stock client opens the shop over HTTP, so the game agent declines stock 0x755D. The reversible Global patch selects HTTPS for both URL constructors and uses 0x75FD for the empty outbound shop request. It keeps the existing action check and 0xB55D response. The opcode signals compatibility only. Authentication comes from the player's in-world connection. Only enable this feature with your own trusted pack and site.

The agent issues a random single-use ticket with 15 seconds to redeem it. HTTPS exchanges it for an opaque server-side handle and redirects to a script-free, window-specific URL. Each window has its own secure HttpOnly cookie. This never creates a portal or admin session. F10 shows the current character and both Silk balances. The website continues to use its own login.

Checkout requires the same live account and server, an explicit review and a single-use order nonce. The database checks and locks the live session in the purchase transaction. Opening F10 again on that account invalidates the earlier handle. Leases refresh every two seconds for the same game entity for at most ten minutes. Disconnect cleanup can take one refresh interval, with a 15-second expiry if the agent stops. Reopen F10 to renew.

Test with two accounts in separate game windows, including with a third account in the website browser. Confirm the name, balance and delivery account. Verify the legacy form with no Origin or Fetch Metadata, reject cross-origin submissions, and check logout, replay and a full chest.

The global client's Silk Charge link is a separate localized entry in `media.pk2/server_dep/silkroad/textdata/textuisystem_6100.txt` named `UIIT_STT_SILKMALL_BUY_SILK_NEW_LINK_01`. Change the populated URL fields for that entry if the button should open your homepage. Include the table alongside the existing cumulative Media entries. This does not process payments.

## Timed services and artwork

Apply the Silk ledger, community shop, and premium time migrations in timestamp order before starting the updated agent. Start the website with the matching code. Allow the agent to publish the catalog from the server Media pack. Verify the shop shows icons and translated tooltips in both browsers.

Test a time ticket on a disposable character. Check the buff after activation and relog, check the daily allowance after overlapping combat windows, and check removal at expiration. Allowances reset relative to activation and only the previous day's unused time can carry forward. Package perks outside the timed bonuses, including queue priority and special quest access, require separate checks.

In the admin portal, Launcher notices can publish a standalone 400 × 300 image. It takes priority over art attached to notices. Remove it to return to the fallback. See the [proxy example](../../tools/smc/community/portal-routes.caddy) for the two routes that need larger request bodies. See the [optional launcher utility](../../tools/launcher-patcher/README.md) for configuring a compatible launcher.
