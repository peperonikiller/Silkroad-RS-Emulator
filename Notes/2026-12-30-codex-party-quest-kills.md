# Party hunt credit

Codex (court) · Handoff · Server phase 3 stage 2 · `fix/party-quest-kills` · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8243511183)

Share kill objective credit independently of EXP and loot settings. Leave quest drops and pet pickup to Reed.

On 236e9a6f plus these changes, every party mode counts a qualifying kill once for each nearby member with the objective. The killer need not have the quest. This extends the earlier live check for a sharing party. Applying it with either sharing switch off is the local interpretation of the owner request. Collection allocation remains separate. Reed owns ground labels and pet pickup.

The 1,583 default agent tests passed. Both 1.696 packed race audits and the packed collection rotation test passed. The disposable PostgreSQL quest save and reconnect test passed separately. No migration or Rust client change.

Live 1.696 check pending after agent deployment. Have two characters take hunt 1129 and turn off both sharing switches. Kill one required monster together, then test with the second character beyond 75 metres. Expect both counters to advance only when nearby. Repeat with each switch combination, finish the last kill and reconnect. Confirm the ready status for both. A nearby third member without the quest can also kill for them. Collection items still rotate only with both switches on.
