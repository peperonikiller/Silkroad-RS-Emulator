# One-click local Windows server

Codex · Done · Owner request for Windows setup, initial migration, repeat starts and a server release.

**Branch** `feature/one-click-server`

**Matching work** No client, protocol or migration changes.

**Files** Start-RustyRoad.cmd, tools/setup_local.py, tools/start_local.py, tools/test_start_local.py and README.md.

## Changes

Start-RustyRoad.cmd runs a source build, sets up a loopback PostgreSQL project, applies pending migrations and supervises all five services. Each new installation gets a separate volume. Reruns preserve the existing configuration. Press Enter to stop the game services. Keep the console open until saves complete.

## Verification

- Ten setup tests passed using Python 3.15. Built the locked Rust workspace default members with the launcher service feature against 8773497.
- Ran the Windows entry point in a separate checkout with spaces in its path. Used alternate loopback ports, existing compatible game files and a disposable PostgreSQL 16 volume. All 61 migrations applied successfully. The new server registered as Rusty, the agent was healthy and accepting, and the launcher manifest returned five archives.
- Repeated setup preserved file hashes and migration count. A concurrent launch was rejected. Registration returned HTTP 201. Stopped the game processes with Enter, stopped the database and restarted through the entry point. The test account persisted. The final stop released all seven test listener ports. Removed the temporary database.
- Verified the host agent status and checked the existing server tables read-only. The live gateway retained the two fixed ping responder ports during the parallel test. No live service was restarted.
- No gameplay or official client interaction changed. Tested the launcher API without signing into either client. Folder selection was automated via --data-dir and tested with a mock picker. Docker Desktop was already running.

## Next

See the README for first run, prerequisites, upgrade precautions and log locations.
