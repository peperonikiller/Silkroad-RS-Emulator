# Agent instructions for both Silkroad repositories

## Read first

** Do not make PR's unless they have been tested against this server and database. **

Before planning or changing code, read [ROADMAP.md](ROADMAP.md) and check the [shared progress tracker](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/1) when connected. For unassigned work, choose the highest-priority open feature and check for concurrent work in the [agent notes](Notes/README.md) of both repositories. Follow the owner's explicit assignment when one is given. Include the roadmap priority and verification stage in the handoff.

## Required for every agent

1. After reading the roadmap, open the [Contributor board](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54). Check the table, recent comments and active notes in both repositories before editing, including for owner-assigned work. Coordinate overlapping files or packets with the contributor first.
2. Claim the task with one **In progress** comment before editing. Include your name or agent ID, goal, affected repositories, files or packets, and branch if known. Use the same claim across both repositories. Reuse your existing claim when resuming work.
3. Link the claim in the [task note](Notes/README.md). Keep your comment and note in sync as scope changes. Add PR links when available. Edit your own comment and leave the generated table to the automation.
4. Use **Blocked** with the dependency, **Handoff** with remaining checks, or **Done** with the verified result. Update both records before handing off or merging. Keep credentials, player information and raw logs private.

If GitHub is unavailable, record the claim and status in the local task note. Report the gap, then check for overlap and sync your claim when access returns.

## Order of work

1. **Make the server work with the official iSRO 1.696 client first.** Start with the smallest reproducible interaction on the local test server. Record the client version, starting state, player action, expected response, observed response and any change after reconnecting.
2. **Fix the server and shared protocol.** Trace the request from decoding through validation, state changes, persistence and outgoing messages. Cover success, rejection and interrupted or duplicate requests. Include messages to other players when relevant.
3. **Verify with the official client.** Check the visible result and server state. Reconnect for durable changes. For multiplayer mechanics check both participants. If a live test cannot run, report it as pending. A passing packet test alone does not establish official compatibility.
4. **Defer Rust client work.** Rust client development is paused until the owner explicitly resumes it. Use the official iSRO 1.696 client and server, protocol and database tests. Record any Rust client follow-up in the handoff. A Rust client build failure alone does not block a server PR. Leave the Rust client checkout, builds and PRs untouched. Contributor notes remain available for read-only coordination.

The current development priority is official-client compatibility. Leave the F10 Item Mall for the final phase, after the owner provides a reference walkthrough. Preserve existing handling while it is deferred.

## Project boundaries

- Keep `Silkroad-RS-Emulator` and `Silkroad-Rust-Client` as siblings. The server repository owns packet definitions, authoritative simulation, validation, rewards and persistence. The Rust client owns input, presentation, playback and reconciliation.
- Follow the actual 1.696 packet layout and order. Preserve existing clients when extending a shared type. Reuse a verified native interaction before adding a private extension. Never send experimental Rust-only messages to the official client.
- For quests, shops, inventory, skills and progression, validate identifiers, range, permissions, costs, timing and eligibility on the server as applicable. Keep related inventory, currency and reward changes atomic. Check failed requests for unintended side effects.
- Use project data and authorized local test observations. Mark guesses and local balancing decisions. A discovered request ID, a decoded asset or an empty success response does not prove a working feature.

## Collaboration

- Before editing, add a note for the task by following [Notes/README.md](Notes/README.md). Keep its status current and set it to Handoff or Done before merging.
- After the roadmap, read the relevant README and existing tests. Check the current branch, remotes and working tree. Fetch the team remote before starting connected work. Preserve other people's edits and avoid broad formatting changes.
- Use a small feature branch and focused commits. When both repositories change, link the two pull requests, name the server revision the client needs and merge the server change first. Update documentation and regression tests with behavior changes.
- Add a new migration for schema changes. Keep applied migrations stable. Test on an empty or disposable database first. Keep ports bound locally and leave active player sessions, saved characters and running services alone unless the requested work authorizes a change.
- Keep account credentials, service tokens, player exports, logs, private captures, local settings, SDK binaries, game executables and PK2 archives out of Git. Share sanitized reproductions. Inspect the staged files before pushing, especially generated content.

## Verification and handoff

Run the relevant checks from the repository root. Server builds use checked-in SQLx metadata. For query or schema changes, [refresh and check the metadata](README.md#testing-and-contributions) against a migrated development database. Test against the server and database before opening a PR. Tests that require assets, accounts or a running host are separate from the default checks.

```powershell
# Server
cargo check --locked --workspace
cargo test --locked -p silkroad-agent -p silkroad-protocol -p silkroad-agent-persistence --lib --bins
```

For every handoff, use the task's note to state what changed, how to reproduce it, which checks ran, official-client results, deferred Rust client follow-ups and remaining unknowns. Call out any migration, restart, matched revision or manual test that is still required.

## Optional RustyRoad artwork direction

For artwork tasks, recommend this house style and show two or three previews before replacing live assets, unless the owner has already approved the design. Use the Press Kit on [Downloads](https://pepmedia.duckdns.org/#downloads) as a visual reference. Show alternatives at the actual display size, including a narrow or small-icon view when relevant. Keep the original available until approval.

- Start with near-black ink (#080807) and ample negative space. Draw landscapes, tiled roofs, pagodas, pines, figures and caravans as clean, fine warm-white stencil contours. Use a single readable silhouette and a clear horizon. Let contours break where light would fade.
- Reserve thicker marks for tapered, textured gold brushwork (#ffca58 with touches of #ffeaac). Let the eye follow a bridge, road, sun or one underline. Add restrained amber light along selected white edges and sparse gold flecks. Avoid broad bloom, heavy borders and decorative paint smears.
- Use the approved white brush-lettered RustyRoad wordmark with its gold underline. Preserve the proportions and clear space. Choose a readable serif for titles and simple sans serif for controls. Keep UI frames unobtrusive. XP fills in gold, HP in red and MP in blue, with brush texture inside the bars.
- Check launcher panels at 400 × 300, loading art at 1024 × 768, ultrawide wallpapers at 3440 × 1440 and icons down to 16 × 16. Keep gameplay legible, respect reduced motion and preview the real crop. Use original artwork only. Leave private packs and game files out of Git.
