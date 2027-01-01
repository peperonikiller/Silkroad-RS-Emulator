# Community management in the admin dashboard

Codex (Pep) · Done · Owner-assigned website priority · feat/community-dashboard

[Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8279639466)

[PR #322](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/322) · Tested and installed from 78dd2fef.

## Changes

Server web UI only. Load the existing community views inside the admin shell, retaining role checks, confirmations and separate local operator access. Add contextual History shortcuts, narrow-screen records and grouped Downloads with the full client first. No game protocol, client, reward policy or database changes.

## Verification

- Base 2c1d3083. The SMC and community Node suites passed 86 checks with 15 environment-dependent skips. Browser checks in Edge used synthetic account and admin data, including a simulated Silk grant with cancellation and confirmation. Tested the six sidebar entries, topic search, history paging and back navigation, notice crop, role restrictions, stale responses and unsaved server settings at desktop and mobile sizes.
- Verified with the running server and database using read-only requests, the hourly configuration check, the public home, forum, rankings, stats and all four public download links. Installed the seven static assets after backing up the previous versions. All served hashes matched and guest requests for protected pages and APIs were denied. No restart or migration required.
- To reproduce, sign in as an administrator and open /admin#silk. Switch to Supporters, History, notices, the staff forum and (as a publisher) news. Check that the same dashboard remains available and Back restores the previous route. No real grants, posts or account changes were submitted. Authenticated production writes remain untested. Official iSRO and Rust client checks do not apply to this website change.
