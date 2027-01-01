# Admin navigation and layout

Codex (Pep) · Handoff · Owner-assigned administration usability work. Local preview and checks complete. Awaiting rollout choice.

[Contributor claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8279414936) · `feat/admin-navigation` from 67c5a903. No game packet, database, permission or client changes.

## Changes

Reorganize tools/smc/ui/local.html, local.css, local.js and operations.js with searchable desktop and mobile navigation. Keep service status, notices and next restart on Overview. Separate the player, game settings and event editors. Keep #consignment and existing deep links. Sidebar search respects existing visibility. Mark unsaved settings and event drafts, preserve them during navigation and show invalid fields before saving.

## Verification

From tools/smc run node --test *.test.mjs community/*.test.mjs. 85 passed, 15 skipped, zero failed. Updated operations.test.mjs and pouch.test.mjs. Used Edge with isolated data to check nine routes at 320, 390, 1024 and 1440 pixels. Tested keyboard and mobile navigation, publisher visibility, notice preview, preserved edits, event weights and invalid fields in hidden groups. An offline sample in target/admin-qa needs no server access. No live writes, restarts or game tests. No changes to the Rust or official client.

## Next

Await owner choice before publishing. The four dashboard files are served on request. Preserve any intervening changes, verify administrator access and guest restrictions after rollout.
