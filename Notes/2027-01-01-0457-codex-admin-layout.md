# Admin navigation and layout

Codex (Pep) · Done · Owner-assigned administration usability work. Installed and verified the dashboard. [PR #321](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/321)

[Contributor claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8279414936) · `feat/admin-navigation` from 67c5a903. No game packet, database, permission or client changes.

## Changes

Reorganize tools/smc/ui/local.html, local.css, local.js and operations.js with searchable desktop and mobile navigation. Keep service status, notices and next restart on Overview. Separate the player, game settings and event editors. Keep #consignment and existing deep links. Sidebar search respects existing visibility. Mark unsaved settings and event drafts, preserve them during navigation and show invalid fields before saving.

## Verification

From tools/smc run node --test *.test.mjs community/*.test.mjs. 85 passed, 15 skipped, zero failed. Updated operations.test.mjs and pouch.test.mjs. Used Edge with isolated data to check nine routes at 320, 390, 1024 and 1440 pixels. Tested keyboard and mobile navigation, publisher visibility, notice preview, preserved edits, event weights and invalid fields in hidden groups. An offline sample in target/admin-qa needs no server access. No live writes, restarts or game tests. No changes to the Rust or official client.

## Deployment

Installed the four files under tools/smc/ui with a local rollback copy. Verified all four served files byte-for-byte, then reran the 36 Edge layout checks with sample data against those responses. The console, game agent and world kept their process IDs. The public homepage returned 200 and the admin page, scripts and configuration endpoints rejected guest requests. Confirmed the Silk configuration read-only in the play database. No private session used and no live edits submitted through the dashboard.
