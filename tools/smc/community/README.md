# RustyRoad community site

The community site is optional. Without community.json the local console keeps its original sign-in. Use Node 22 or later on Windows. The game agent and site share the game database. Back it up before applying changes.

1. Build the matching agent and apply the normal migrations including 20261231143000_console_gold.sql. Install the locked packages in this directory with `npm ci --omit=dev --ignore-scripts`.
2. Set SILKROAD_SMC_ROOT to the game server directory. Its .env needs DATABASE_URL. From this directory, pipe a private JSON object containing character, email and numeric server into `node setup.mjs`. The character must belong to the intended operator and have no email or the same email. This grants website admin rights only. On a manually migrated installation, `--apply-gold` can apply just the gold migration from this checkout. Keep personal details out of source control.
3. Run `node provision.mjs` once as the Windows user who starts the panel. It creates the restricted rusty_website role and saves the Windows-protected connection under %LOCALAPPDATA%/SilkyRoad/SMC. The site will refuse to run with broad database privileges. Do not copy that file to another machine. Keep the setup scripts off the public path. Copy the application files and installed dependencies under the deployed SMC directory. Create %LOCALAPPDATA%/SilkyRoad/SMC/community.json with `{"publicHost":"game.example.org","server":1}` using your actual host and server ID. Restart the panel with Local-SMC.ps1. Keep its listener on loopback. The local operator fallback is /operator.
4. Terminate HTTPS at Caddy. Proxy only /, /b, /community/*, /admin, /smc.css, /smc.js and the dashboard endpoints /api/{logout,config,overview,players,items,change,settings,schedule,notice,restart}. Pass the original host, overwrite X-Rusty-Portal with caddy and let Caddy set the forwarding headers. Keep operator sign-in, health and diagnostics private.
5. Sign in using the linked email and game password. Existing players use /#link. The forum uses the highest listed character by level, XP, last logout and ID. This schema has no cumulative playtime. Players may edit a motto or opt out of public listings. Gold and item changes require the whole target account to be offline.
6. On the host, open http://localhost:17888/#sender to configure Brevo. Verify the sender with Brevo first, then confirm the test code. Verify your own address under Account to allow password recovery. Unconfirmed addresses cannot reset a password. Turning delivery off also removes the saved key. Windows protects it for the user running the panel.

Run `node --test portal.test.mjs` here. RUSTY_PORTAL_TEST_DATABASE must point to a disposable loopback PostgreSQL copy with the game and website schemas installed. The integration test creates sample records. The provider test uses a mock and never sends mail.

## News and profiles

Website admins can open /admin#silk, /admin#supporters, /admin#history, /admin#notices, /admin#new/news (publishers) and /admin#forum/staff without leaving the dashboard. Community forms share the public site's handlers and session checks. The standalone operator console does not load them. Existing public hash links remain available. The newest news entry supplies the 400 × 300, scriptless /community/launcher panel. The original launcher has a compiled third-party banner address, separate from the notices and Media links. Hosting this route alone does not redirect it.

Only staff can see staff discussions. The database owner can pin a trusted staff topic by setting pinned and staff_character on a staff post owned by that character's user. Normal website roles cannot write these fields. Player histories exclude staff posts and hidden content. Signed-in players can open listed profiles and guilds. For a crest, log out of the game and select a 16 × 16 PNG or BMP on the guild page. Guild level 4 or leading union guild level 5 and the proper scroll are required to register. Deletion requires the corresponding removal scroll. The game agent validates and spends it.

To upgrade an existing portal, back up the database, stop the website and apply schema.sql and upgrade-grants.sql together as the database owner. Preserve the protected website connection and run the updated agent before opening the portal. See [native launcher releases](../../../docs/systems/launcher-updates.md).

## Portal artwork and distribution

Only accounts with a non-deleted GM character on this server can publish News. The website chooses the highest-level eligible GM at publication. Markdown supports headings, lists, emphasis, code, quotes and HTTPS links. Raw HTML and embedded external images are disabled. STR and INT bylines indicate a stat more than 15% above the other, with Hybrid for the middle band.

For static character portraits build the optional offline renderer with `tools/smc/build-wardrobe.ps1 -Client CLIENT_CHECKOUT -Server SERVER_CHECKOUT -Build FRESH_DIRECTORY` under PowerShell 7. Use the matching Rust client source (tested with 53a4ed8) and set CARGO_TARGET_DIR explicitly. Install the resulting debug/silkroad-rust-client.exe as wardrobe.exe in the protected SMC profile. This separate build renders one pose with equipment from server-side packs into a 240 × 310 PNG. The website can also extract a still frame from an older 16-frame strip. It never opens the game. A portrait is the fallback. Omit the renderer from public downloads.

Install reviewed ZIPs named RustyRoad-Global-VERSION.zip for the full Windows installation, RustyRoad-Launcher-VERSION.zip for the launcher alone or RustyRoad-VERSION.zip for the Rust client under downloads in the protected SMC profile. Restart the site after adding a release. The site selects the newest version per product and computes SHA-256 from the served file. Full Windows downloads accept single byte ranges with the file hash as a strong ETag. Launcher notices use the existing gateway news table. The newest visible cropped artwork appears on /community/launcher. Save the schema and grants before upgrading and reinstall locked Node dependencies.

## Admin history and community languages

The GM commands filter shows in-game console operations and developer dot commands. Apply the updated `history.sql` before restarting the website and game agent. The agent writes through its game database connection. The website role may read the history view but cannot set the in-game marker. Only staff sessions with console access are recorded. A website administrator account alone does not grant game privileges.

The operator column identifies the account and the active character. The target or details column gives the character, monster, item, quantity or requested change as appropriate. Queued means accepted for processing, without guaranteeing delivery or pickup. Rejected grants, unsupported console commands, denied developer commands, item quantities of 100 or more, enhancements from +10, monster batches of 10 or more, stat grants from 100, skill point grants from 10,000 and level increases from 10 are marked for review. No raw console payloads, chat or command replies are stored. History starts at deployment. The writer is asynchronous and reports a failed batch in the agent log. A database outage can leave gaps.

For an existing site, apply the console and Silk migrations first. As the database owner run `psql -1 -v ON_ERROR_STOP=1 -f history.sql` on the website database before updating the Node files. Provisioning installs the same objects for new sites. Serve languages.js with the other static assets. The language picker remembers English, Turkish, German, Spanish or Arabic on this browser. Keep player content, game labels and official button names intact.

History under Community management requires a website admin. Character receipts show committed changes and use a single-use operator binding made before dispatch. Abandoned requests never count as grants. Old receipts without a binding carry no operator. The separate local console has no individual website account. Silk grants and hourly settings attach their target in the same statement as the journal entry. The ledger excludes player purchases and automatic earnings. Administrative actions store event labels and IDs without message bodies, credentials or login email addresses.

Review flags use absolute changes per receipt of at least 10,000,000 gold, 10,000 SP, 10 levels, 100 items or 1,000 Silk, plus all hourly and monthly rate changes. Flags are review prompts. They do not block actions or detect split grants. Keep database backups private.

## Supporters and hourly Silk

Apply the game migrations through `20270101034500_silk_afk.sql`. Existing sites with Discord linking should then apply `silk.sql`, `history.sql` and `supporters.sql` together as database owner and reload the portal. Fresh provisioning includes these files. Use the updated game agent to supply idle times to the three-argument `silk_online` function. Existing hourly progress and Premium payouts carry over. Under Admin → Silk choose the currency and rate in effect at hour completion. A zero rate pauses earning. AFK timeout defaults to five minutes. Set it to zero to count all online time. Changing the timeout has no effect on stall or connection lifetime.

The server owner handles eligibility, approval, price and payout setup in Discord. Enable Server Members Intent. In Admin → Supporters, select the actual monthly Discord tier and save a whole Premium Silk amount. No selection or zero pauses payouts. The list includes all Discord subscription tiers and unlinked members. It uses a complete member scan once a minute and discards stale results. The bot checks Discord-managed subscription listing IDs, never role names, boosts or the manual Supporter label. The list shows role membership, not payment amounts, refund history or billing dates.

Each current member with a linked account gets one credit per UTC calendar month at the first successful sync while eligible. This can mean two credits close together across a month boundary. There is no backfill or reversal on cancellation. Both the game account and Discord identity are checked for duplicates, even after relinking or changing the rate. Unlinking does not cancel billing. Confirm the rules and benefit with Discord before enabling. Verify the tier, link status and credit after activation.

Use `SILKROAD_MALL_TEST_DATABASE` with an isolated, migrated and provisioned local test world for `node --test supporters.test.mjs mall.test.mjs`. Use a website-role connection in `RUSTY_PORTAL_TEST_DATABASE` for portal route tests.

## Bug reports

For an existing site apply `psql -1 -v ON_ERROR_STOP=1 -f bug-reports.sql` on the portal database as owner. Update the /b allowlist in portal-routes.caddy and reload the website. The shortcut redirects only to /#forum/bugs and discards query parameters. Reports are public. The existing account, moderation, verification and posting limits apply. The sign-in prompt from this board returns to the bug editor.

Use the matching launcher patcher for the button, not a general Media.pk2 release. Without the matching executable change the old control still goes to Facebook.

## Forum moderation

For existing installations, back up the play database and apply `moderation.sql` as its owner after the website role, grants and `history.sql` are installed. Use `psql -1 -v ON_ERROR_STOP=1`. Fresh provisioning installs the moderation migration. Restart the website only.

Admins can edit, pin, lock, archive or trash a discussion. Replies have their own edit, archive and trash controls. News edits require a GM character too. Staff edits preserve attribution and show a timestamp. History records the operator, action and topic or reply ID without copying the text. Archived posts and previously hidden posts remain private to admins until restored.

Trash is private. Restoring a post returns it to its prior state. A trashed topic includes its replies. Restore the parent before managing individual replies. After 72 hours the post becomes inaccessible even to admins. Cleanup runs at website startup and every minute, including after downtime. The restricted website role can invoke the expiry function but has no general DELETE permission on posts. The integration test must use a disposable loopback database with a name beginning with rr_, test_ or qa_.

## Bug report status

For existing sites run `psql -1 -v ON_ERROR_STOP=1 -f bug-status.sql` as the database owner after installing moderation. Restart the website. Fresh provisioning includes this migration.

Reports start Open. An admin can open a report, select Open, In Progress, Fixed or Closed and press Update status. The status is public. History records each transition with the moderator and topic ID. Lock and Unlock control replies independently. Archiving or restoring a report preserves its status.

## World pages and cart

Install the matching game agent, apply migration `20261231220000_world_sightings.sql`, and reload the portal. The website reads the local agent's authenticated world report. It hides stale reports and never needs direct access to the results table. Last kills begin with this release, scoped by shard and monster reference. Only enabled public timers and live public Uniques appear. Private encounters are excluded. Timers pause on the page while a Unique is alive. Carnival lists up to eight actual schedule windows in server time. Job account totals include accounts without a trained job character. The population chart keeps up to 60 anonymous minute samples in memory and starts over when the website restarts.

Display preferences and up to 80 saved topics are local to the signed-in account on this browser. Forum reads still enforce access checks.

The F10 cart belongs to one ten-minute game shop session. Opening a new session clears it. Add up to 30 packs, adjust quantities and review both Silk totals before confirming once. Each pack is delivered to the Item Chest. The database rolls back the entire order if any delivery or debit fails. Single-item Review is still available.

## Optional Discord integration

Use the public website over HTTPS. Review the public Terms of Service at /community/discord-terms and privacy policy at /community/discord-privacy before adding their full HTTPS URLs in the Discord Developer Portal. Customize the operator, support links and service rules for your deployment.

Apply the game migration for community activity. On an existing website apply discord.sql once as the database owner. Fresh provisioning includes it. Keep the portal and agent on the same shard. Install the locked dependencies with npm ci --ignore-scripts --omit=dev.

Create a Discord application, add the exact HTTPS redirect /community/discord/callback on the public host, and leave the Interactions Endpoint URL empty. Run Discord-Setup.ps1 locally as the Windows account hosting the website. Supply -GuildId for the server and -StatsId, -StatusId and -GlobalsId for the three text channels. The form reads the public host from community.json. Invite the bot with bot and applications.commands scopes. Only View Channels and Send Messages are needed, with no privileged intents. Restrict those permissions to the intended channels. The protected settings stay in the Windows user's SMC directory. The website reloads them automatically.

Players sign in normally, open Manage account, enter their current password and approve Discord. One Discord identity maps to one account. Only identify is requested. Login and unlink use the normal HTTPS site. Discord sessions cannot administer the website. Unlinking ends those sessions. Discord sign-in never changes the game password or secondary code.

Use /stats in #rusty-bot for a private reply. The highest level and guild reflect the highest active character. The current shard's active characters contribute to totals. Kills and gameplay gold changes start at the migration date. Transfers, storage, dropped gold and real money are excluded. Counters are asynchronous and not an accounting ledger.

#server-status has a single editable status post with an online count, transition notices and restart warnings from the shard. The bot polls for health and updates the count at most once per minute. #globals carries only accepted public Global chat scrolls. It suppresses mentions and uses yellow ANSI formatting on clients that support it. Item links become [item]. During downtime the relay lease expires after 30 seconds. On reconnect the bot discards lines more than 90 seconds old. Joining Discord does not automatically link an account.

### Optional membership roles

Enable Server Members Intent in the Discord Developer Portal and grant the bot Manage Roles. Keep the bot above Members, Player and [GM] and below privileged roles. These three automatic roles need zero server permissions. Use channel overrides for access. Give the bot explicit View Channel and Send Messages access in the protected category so it can still post and handle commands. Deny View Channel to @everyone and allow it for Player and Staff. Test before hiding existing channels.

In the local SMC settings directory, create discord-roles-GUILDID.json with the actual guild ID in its filename. Set the JSON keys `members`, `player`, `gm` and `staff` to the respective Discord role IDs as strings. Reload the portal. The file is optional and belongs outside source control. No message content intent is required.

After startup and every 30 seconds after each pass, the bot reconciles human members who have completed screening. Members is automatic. Player mirrors the website link and [GM] mirrors Staff. Assign Staff, Developer and Lead Developer manually. A manual Supporter label has no effect on paid membership. Never use the managed labels for privileged access. During downtime role removal waits for the next successful pass. If sync fails, verify names, IDs, permissions and hierarchy. Disabling sync leaves existing assignments in place.

Run node --test discord.test.mjs discord-roles.test.mjs against a disposable portal database as described above. Discord replies are mocked. To verify a deployment, link a test account, sign out, sign in with Discord, run /stats from that account, and compare a single Global scroll in game and in #globals. Check that unlinking invalidates the Discord session.
