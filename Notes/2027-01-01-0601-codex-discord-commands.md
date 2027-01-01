# Discord player commands

Codex (Pep) · Done · Owner-assigned server portal work · feat/discord-player-commands
[Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8280535559) · base 3a14c593

[PR #325](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/325) · code d1fd7085

Installed the portal files after backup and restarted only the website and bot. Discord's guild command list returned all eight names and the status relay renewed. Existing Discord settings, game processes and wallets stayed intact. No database migration, game packets, client or iSRO change.

- Portal and dashboard tests passed 96 checks with 15 environment skips. Separate Discord tests passed 15 checks on a disposable PostgreSQL schema with synthetic accounts, including duplicate links, caller-only balances and immediate unlink.
- Checked the live restricted role in a read-only transaction with an unlinked test identity. The installed handlers retrieved the public events and Uniques report. Verified the HTTPS guide, disclosures and account script.
- Run /help in a guild channel with commands enabled. Check /link, /status, /events and /uniques there. Use /silk, /characters and /stats from a linked player in the configured stats channel. Compare against the Item Mall and character list. Elsewhere account commands should only point to the channel.
- Interaction events and linked balances were tested with fixtures. A real member's private Discord reply was not viewed.
