# Integrated Windows launcher

Codex (Pep) · Done · Owner-assigned, stages 1–3 · [Board](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8112640202)

Branch `feature/integrated-launcher` based on server `8aab444`. No Rust client changes or new packets.

## Changes

The integrated release in `tools/multi-client` uses the verified launcher preparation in `tools/launcher-patcher`. The official launcher keeps its top-level window, artwork, notices, update checks and first Start. The selector docks beneath it. Making the updater a child window caused a native crash and was removed.

After Start, additional windows share the same files and server. Localhost applies to one launch and uses the dedicated local handoff if the same gateway owns both listeners. The local view shares graphics, layout and large packs while keeping a distinct Media gateway record. The first server stays selected until the last client exits. Closing and reopening the selector recovers the lock.

## Verification

Disposable Global 1.696 installation with RustyRoad updates. Release builds for both launchers passed. 13 launcher tests and 11 patcher tests passed, plus opt-in patched installation, pack/profile, archive isolation and running-profile checks. The integrated Clippy check passed. Checked graphics file identities with the clients open. No F10 or Rust gameplay check required.

Verified three concurrent official clients on a disposable installation. The first used the public agent, the second used the dedicated loopback gateway and stayed on the local agent after login, and the third returned to the public gateway. Both routes reach the same Rusty deployment. Confirmed shared settings and the one-shot override. The owner approved publication.

## Release 3.0.0

Clean 1.657 does not satisfy the verified launcher and game checks. The guide starts with SilkroadOnlineGlobal_Official_v1_657.exe and requires an official update to Global 1.696 before saving the original launcher. Availability of that publisher update path was not tested. Added early build checks before profile creation. Running the fresh 1.696 fixture exposed a missing coordinator preference. Save the verified route before publishing the private folder.

After the fix, 13 launcher and 12 patcher tests passed, plus a fresh archive setup, reuse and loopback test with local Global 1.696 files. The portal suite passed 6 tests with 2 skipped. Only Silkroad.exe and START-HERE.txt are in the ZIP. Public download matched the package hash. Verified clean setup directions on the public site, private Bridge visibility and exclusion of the previous release. Published instructions in five languages.

[Launcher PR #147](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/147). Separate deployment review in progress for #144, #145 and #146. No game protocol change in this PR.
