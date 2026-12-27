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

## Shared installation follow-up

Done in [#149](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/149) on feature/rustyroad-shared-install. Owner requested RustyRoad only with localhost on the same game files. Check the stock client routing contract, remove the server picker and private pack setup, then verify before replacing 3.0.0. Same board claim.

[Forgotten World #144](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/144) and [Monk’s Token checkout #145](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/145) review done. The combined workspace passed 1,570 tests excluding the optional packet viewer (no local wpcap.lib). The two additional tests against Global 1.696 passed for the 22 dungeon variants and the token dealers. No live dungeon walkthrough. Pillar rate and time limits remain documented estimates. Combined review of #146 and #148 completed. All four gameplay PRs merged.

### Release checks

3.1.0 replaces the selector with a single shared RustyRoad installation. Localhost applies only to the next extra window. The full Global 1.696 ZIP includes the icon, launcher, original backup, packs and instructions. Only source and documentation are tracked. Both downloads were verified by hash and the full archive served matching first and last byte ranges. The old public launcher URL returned 404.

The owner tested the extracted 17-file archive through the 1.701 update. Verified three simultaneous windows at login in order, RustyRoad / localhost / RustyRoad. Launcher and patcher suites, the dedicated shared-install fixture and launcher lint passed. Portal suite passed 28 with 5 skipped.

Review done for [fortress changes #146](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/146) and [combat retargeting #148](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/148). Combined with #144 and #145, agent, protocol and data suites passed 1,388 tests. Five additional archive checks passed on both Global 1.696 and the updated packs. No live fortress or dungeon walkthrough.
