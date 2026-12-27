# Integrated Windows launcher

Codex (Pep) · Handoff · Owner-assigned, stages 1–3 · [Board](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8112640202)

Branch `feature/integrated-launcher` based on server `8aab444`. No Rust client changes or new packets.

## Changes

The opt-in integrated build in `tools/multi-client` uses the verified launcher preparation in `tools/launcher-patcher`. The official launcher keeps its top-level window, artwork, notices, update checks and first Start. The selector docks beneath it. Making the updater a child window caused a native crash and was removed.

After Start, additional windows share the same files and server. Localhost applies to one launch and uses the dedicated local handoff if the same gateway owns both listeners. The local view shares graphics, layout and large packs while keeping a distinct Media gateway record. The first server stays selected until the last client exits. Closing and reopening the selector recovers the lock.

## Verification

Disposable Global 1.696 installation with RustyRoad updates. Release builds for both launchers passed. 13 launcher tests and 11 patcher tests passed, plus opt-in patched installation, pack/profile, archive isolation and running-profile checks. The integrated Clippy check passed. Checked graphics file identities with the clients open. No clean retail archive or new downloadable patch was exercised. No F10 or Rust gameplay check required.

Verified three concurrent official clients on a disposable installation. The first used the public agent, the second used the dedicated loopback gateway and stayed on the local agent after login, and the third returned to the public gateway. Both routes reach the same Rusty deployment. Confirmed shared settings and the one-shot override. Public release is on hold for owner review.

## Next

Keep the preview local pending owner review. No public download replacement, PR or launcher deployment. Code committed locally in `ed6f931`.
