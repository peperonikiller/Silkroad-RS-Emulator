# Existing job NPCs and outfit identity

Codex · In progress · Owner assignment, roadmap 10, stages 1–2. Check existing trade NPCs, suit slot, bonuses, party rules and alias display.

**Branch and pull request** `fix/native-job-menus-and-identity`

**Matching work** Rust presentation if needed. No private packet extensions.

**Files and packets** silkroad-agent/src/game/jobs, world, merchant, party, visibility, equipment and related tests, docs/systems/jobs.md. Check native target menus, outfit moves and player spawn.

## Changes

Trace the 1.696 menu routes and remove locally placed duplicates. Check pending party invites and alias display on suit changes.

## Verification

Pending. Use isolated local fixtures only.

## Next

Check two clients, menu selection, equip, party and reconnect with disposable characters.
