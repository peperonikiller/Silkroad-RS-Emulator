# Admin operations

## PvP scheduler

Use **Administration → PvP scheduler** to see current queues, players in matches and registration closing times. The game reports every three seconds. The console ignores reports older than 18 seconds. An agent acknowledgement confirms the saved revision was loaded. A running match keeps its original settings.

Each event starts in **Use server settings**. This keeps the original rotation, event switches and windows, including servers with Styria disabled. Choose **Off** to stop new registrations for one mode, or **Custom schedule** to replace its hours. **Reload** discards unsaved edits. Fortress War is informational and continues to use its own guild application and payment rules.

- Times refer to registration opening on the server clock (Chicago on Rusty). Choose weekdays, first opening, repeat interval and number of openings per day. The last start must be before midnight. A window can finish on the next day.
- The four Battle Arena modes and Styria share the Arena Manager. Allow the registration time, match time and two additional minutes between custom starts. Capture the Flag uses a separate desk. Both Survival modes share their own queue desk. A custom slot takes priority over the stock rotation. Conflicting custom slots are rejected, including overlaps into the next week.
- Minimum and maximum counts apply to each side of a match, or the whole field for solo Survival. Map capacity, group size and game eligibility still apply. Styria requires level 70 or higher. Full Survival matches can start before the wait expires. The wait controls how long to give smaller matches to fill.
- The game keeps existing registrations under the policy that opened them. Check the live closing time when changing an active desk. Changing the schedule does not install missing maps or turn on a disabled gameplay system.

The dashboard writes a validated, revision-checked `pvp.json` beside the local settings file. The agent uses the directory of `SKRILLAX_SMC_SETTINGS`, publishes `pvp-status.json` there and retains its last valid plan on invalid input. Keep this directory private. Use the panel to revert to server settings.

## Server health

**Administration → Server health** shows host CPU, RAM, disk space and network rates on Windows. Charts accumulate up to five minutes of samples while viewed. A blank value means that a reading is unavailable, including the first sample for rates. Network totals include traffic from other applications and can include virtual adapters.

Service rows show listener checks and, where a process can be identified, uptime, CPU share and working set. The database may be behind a local proxy. Login readiness checks the game agent status plus the gateway and database listeners. This does not simulate a full player login. The session summary includes offline hunts.

Scheduled restarts use the same per-port file and notices as before. Moving the form does not enable restarts or change its timing. Manual restart remains in Overview.
