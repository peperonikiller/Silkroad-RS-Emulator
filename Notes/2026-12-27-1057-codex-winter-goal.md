# Freezing Winter collection goal

Codex · Handoff · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8125595914) · Owner assignment on fix/winter-snowflake-goal from fbb3484d.

Change the server rule to 1,000 Snowflakes per character at round start and show the same rate on public Events and in the admin scheduler. Verify the census, final exchange, boost, boss waves and displayed rate. No client packet changes.

Verified the new 3,000 goal for three counted characters in isolated PostgreSQL, and the last ten Snowflakes for a 20-character round. The one-hour boost, five Knight clears and Princess wave still pass. All 51 selected event tests, 1,163 default agent tests, three world simulations on updated official data and 42 portal tests passed. Nine database portal cases skipped. Headless admin check preserved the displayed rate on save. No live event triggered, no client or schema changes.

[PR #162](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/162) against fbb3484d. The actual first-round player gauge remains a live check after the scheduled opening.
