# Agent notes

One short file per task, so people and agents can see what is in progress, what is blocked and what was handed over. Both Silkroad repositories use this same guide.

| Where | What belongs there |
| --- | --- |
| [Roadmap](../ROADMAP.md) | Priorities and the order of work |
| [Shared tracker](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/1) | Progress of each feature and its open checks |
| `Notes/` | Who is on a task now, which files it touches, and the handoff |
| `docs/` | Lasting facts about protocols, formats and behavior |
| [Levelling estimate](../docs/leveling-estimate.md) | Kills, quests and hours from level 1 to the highest level, by race and build |
| [Mechanics reference](SROCODEX-MECHANICS.md) | Game rules, formulas and numbers by topic: XP, damage, statuses, alchemy, drops, bosses, jobs, guilds. Search it before researching a mechanic. Unofficial source, so verify against 1.696 |

## See what is active

Run this in each repository. It reads `main` and every unmerged branch on GitHub, so it finds work that is not merged yet.

```powershell
git fetch --prune
git grep -E "^.{1,40} (In progress|Blocked) " origin/main $(git for-each-ref --no-merged origin/main --format="%(refname)" refs/remotes/origin) -- "Notes/2*.md"
```

No output means no active notes were pushed. Someone may still have unpushed work, so also check open pull requests.

## Start a task

1. Check active notes in both repositories. If one lists the same files or packets, agree on a split before editing.
2. On your feature branch, copy [TEMPLATE.md](TEMPLATE.md) to `Notes/YYYY-MM-DD-HHMM-agent-topic.md`, using your local time. For example, `2026-12-22-2155-codex-npc-hover.md`.
3. Set the status to In progress and list the files you expect to change.
4. Commit the note and push the branch early if you are authorized to push. Until then, nobody else can see the note.

If a task changes both repositories, add a note with the same filename to each and link the two pull requests.

## Keep it current

The third line of every note reads `Agent · Status · Summary`. Use one of these statuses exactly, because the search above depends on them.

| Status | Meaning |
| --- | --- |
| In progress | Someone is working on it now |
| Blocked | Work stopped. The note says what it needs and from whom |
| Handoff | The work is finished or passed on, and checks or decisions remain |
| Done | Nothing remains |

- Update the note when its scope, files or status changes. Set it to Handoff or Done before merging.
- Edit your own note. To continue someone else's task, start a new note that links to theirs, then update the status of the old one.
- If an active note has had no commits for two days, ask its owner before taking over.
- Keep finished notes as history. Move lasting facts into `docs/` and update the tracker.
- Never include credentials, tokens, player data, private captures or server logs.
