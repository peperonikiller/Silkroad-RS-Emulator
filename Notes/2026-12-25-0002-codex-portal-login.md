# Administrator sign-in for the local console

Codex · Handoff · Owner request for local portal authentication.

**Branch** `feature/local-portal-login`

**Matching client work** None.

**Files and endpoints** tools/smc local dashboard, login, logout, protected APIs, tests and documentation.

## Changes

Require an administrator password for the local console. Keep the verifier in the host profile outside the repository.

## Verification

All 19 console tests passed. A live Edge check verified locked startup, login, scheduled restart settings, player controls and logout. All 11 restricted routes rejected unsigned requests. No changes to either game client.

## Next

For new installations configure a login on the host and restart only the portal. Existing local settings and scheduled restarts are preserved. No database migration.
