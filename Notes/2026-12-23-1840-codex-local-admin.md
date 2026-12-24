# Direct administration from the local server portal

Codex · Done · Priority 14 owner request. Direct localhost administration verified in the browser on the play host.

Server branch `feat/local-dashboard-notices` from `e675f31`. Windows local mode now starts an administrator session from the portal. It checks the local connection, host, origin and browser headers and refuses forwarded requests. Trust extends to other users and applications on the same PC. Managed profiles keep their original access flow.

Open [localhost:17888](http://localhost:17888/) or refresh a previously read-only tab. Verified Administrator, the eight editable fields and the notice composer. Saved a temporary loot rate in an isolated settings directory and verified it survived reload. All six console tests passed, including rejected requests and stale revisions. The live settings file remained unchanged and no announcement was sent. Only the local console restarted. No game client change, agent restart or migration is needed for this update. Saved gameplay changes still take effect at agent startup.
