# Item Mall and account Silk

The community site sells packages from the server's Media tables. Purchases debit the signed-in website account and deliver to its in-game Item Chest. Normal and Premium Silk are separate account balances. These are game credits only.

## Install and test

1. Back up the database and apply the server migrations including `20261231163000_silk_mall.sql`. New community site provisioning installs the wallet functions after that migration. On an existing site, run `tools/smc/community/silk.sql` in a single transaction as the schema owner. Keep the website on the restricted `rusty_website` role.
2. Deploy the matching agent and community site. On startup check the catalog count for this server. The importer matches enabled normal and premium shop tabs to package contents and a single positive price in policy 2 or 2048. It excludes ambiguous prices and unsupported bundles. Review item usability before advertising a release.
3. Use the Silk admin page to credit a test character's account. Set Premium Silk per hour to zero to pause accrual (default). Active time accumulates per account across sessions in the world. Login and character selection do not count. A long gap between samples earns nothing. The rate at completion determines the payout.
4. Verify a web order on a test account. Check the journal, both balances, chest notification and collection. Duplicate submissions using the same request ID must debit once. Check that a full chest rolls back the debit.

## Native F10

The 1.696 game uses a web shop. Set both `WebMallAddr` and `WebMallAddr2` in the server Media `type.txt` to your own `example.org/community/gameMallGate.asp`. Follow [native launcher updates](launcher-updates.md) and verify the installed entries before enabling F10. Direct game launches can skip updates.

The initial navigation uses HTTP. Redirect only that host and path to the same HTTPS path with the query intact. Avoid logging query strings at every layer. Do not serve sign-in or payment controls over HTTP. Set `SILKROAD_LOCAL_MALL=1` or create `configs/local-mall.enabled` in the agent working directory to opt in. Otherwise the game receives a failure response.

The agent answers 0x755D with 0xB55D and a short-lived ticket. The gate consumes the ticket once and redirects to a script-free catalogue at `/community/game-shop` without the query. Tickets expire after two minutes and cannot sign anyone in or authorize purchases. The embedded browser cannot parse the modern portal bundle.

Open `/#mall` in a separate modern browser and sign in to the same account. Expand **Connect your in-game F10 shop**, enter the eight-digit code displayed inside the game, and approve only your own screen. Click **Refresh** in the game. Approval lasts up to ten minutes. Logging out of the site or opening another F10 session for the account ends it. Review and confirm the selected package in the game. The game browser needs HTTPS cookies. It never asks for a password.

Only the dedicated native checkout can accept legacy forms with missing Origin and Fetch Metadata headers. It requires a separate HTTPS cookie, an active portal approval and a single-use order nonce. Website APIs still require an exact Origin for every POST. Test both the game window and an independent browser with JavaScript disabled.

The global client's Silk Charge link is a separate localized entry in `media.pk2/server_dep/silkroad/textdata/textuisystem_6100.txt` named `UIIT_STT_SILKMALL_BUY_SILK_NEW_LINK_01`. Change the populated URL fields for that entry if the button should open your homepage. Include the table alongside the existing cumulative Media entries. This does not process payments.

## Timed services and artwork

Apply the Silk ledger, community shop, and premium time migrations in timestamp order before starting the updated agent. Start the website with the matching code. Allow the agent to publish the catalog from the server Media pack. Verify the shop shows icons and translated tooltips in both browsers.

Test a time ticket on a disposable character. Check the buff after activation and relog, check the daily allowance after overlapping combat windows, and check removal at expiration. Allowances reset relative to activation and only the previous day's unused time can carry forward. Package perks outside the timed bonuses, including queue priority and special quest access, require separate checks.

In the admin portal, Launcher notices can publish a standalone 400 × 300 image. It takes priority over art attached to notices. Remove it to return to the fallback. See the [proxy example](../../tools/smc/community/portal-routes.caddy) for the two routes that need larger request bodies. See the [optional launcher utility](../../tools/launcher-patcher/README.md) for configuring a compatible launcher.
