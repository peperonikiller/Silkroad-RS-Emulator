# Downloads manager

Codex (Pep) · Done · [Shared claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8286900372) · feat/admin-downloads-0101

Owner-assigned admin Downloads screen and public listing in tools/smc/community. Portal UI, server handlers, tests, and setup documentation. Includes tools/smc/ui, operations tests and source link translations. No game protocol changes.

Added a protected release library to Community and the RustyRoadBot source link to the player download card. Includes version rollback, hiding, titles, descriptions and an audit record. ZIPs are staged by the operator. Checked the editor with fixtures in desktop Edge and at 375 px. The combined portal suite passed 73 tests and skipped 16 with missing dependencies. Installed with owner approval. Verified the public HTTPS page lists the bot ZIP and links to Coldsac and OasisBot, keeps the bridge private and rejects anonymous settings requests. No production listing was changed in the editor.
