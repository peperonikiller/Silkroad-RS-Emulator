# Storage keeper rune exchange

Codex (Marsh) · Handoff · Owner-assigned priority 10, stages 1–3. Enable the two sealed rune exchanges on the server.

**Branch** `fix/sealed-rune-exchange` · [Draft PR #224](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/224) · [Contributor claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8179204478)

## Changes

The jobs menu and ticket handler in `silkroad-agent/src/game/jobs/{mod,tickets,tests}.rs` route 7046 options 2D and 2E through the existing NPC dialogue and inventory checkout. Accepting the first choice on 30D4 trades every matching bag seal for a graded rune. The offer can be answered only once. The batch must fit in full. See [jobs](../docs/systems/jobs.md#storage-keeper-rune-exchanges) for the item codes and dialogue.

## Verification

- Official client displaying 1.706, local server and database, keyboard, mouse and screenshots. At the Constantinople inn master, a civilian carried five seals of each family across MALL, PRE_MALL and EVENT stacks. Cancelling preserved all ten. Confirming magic granted five magic runes and left all reinforcement seals intact. Repeating magic showed the empty exchange message and granted nothing. Confirming reinforcement granted five reinforcement runes. Inventory and saved rows matched after reconnect, with unchanged gold and unrelated items. The English reinforcement greeting mentions magic, but its choice and receipt identify reinforcement.
- Workspace check passed. Agent, protocol and persistence tests passed with 1,729 passed and 357 ignored. A separate run of all nine ticket and rune tests passed including the installed Media.pk2 catalog. Capacity rejection, expiry and duplicate answers were tested automatically.
- Rust client excluded by owner. No matching revision or migration required. Restart the agent to deploy.

## Next

**Equal odds are placeholders until the correct values are found.** Each magic result has a 1/60 chance and each reinforcement result has a 1/5 chance. Historical grants do not establish server weights. Verify the rates against an authoritative table and repeat the client checks on the 1.696 reference build when available.
