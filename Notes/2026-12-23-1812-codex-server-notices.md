# Local management panel and game notices

Codex · Handoff · Priority 14 owner request. Local console startup and server notices deployed. Live client comparison pending.

Branch `feat/local-dashboard-notices` from `f1be8f1`. Matching Rust branch of the same name. The play host starts Local-SMC with its normal startup script, passes the local settings file to the agent on startup and provides an admin shortcut. Host paths and credentials stay local. No migration. The agent was updated after a 45-second idle check. No other game service restarted.

The [notice trace and reproduction](../docs/server-notices.md) document the iSRO 1.696 handler. Static inspection and packet tests verified source 7 and UTF-8 length. Two nodes accepted the empty-world test and the new agent logged zero recipients. No live client or reconnect claim.

The local browser showed all three services online. Starting the host with the dashboard stopped restored it, retaining all game service PIDs. Six Node tests, 90 protocol tests and 134 agent tests passed with 51 ignored agent tests. Three targeted packed-data tests also passed. Rust received a simulated packet and rendered the banner and chat in NVIDIA preview. Remaining check is a live two-client broadcast with testers.
