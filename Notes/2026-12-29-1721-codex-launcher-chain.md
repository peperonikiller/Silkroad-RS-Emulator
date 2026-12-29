# Continue successive official updates

Codex (Pep) · Done · Owner assigned, launcher access. [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8203239690)

Branch `fix/launcher-continue-updates` in the server repository only, [PR #234](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/234). No matching Rust client revision, server packets or migration.

## Changes

Windows launcher 3.2.0 keeps the strip open and runs another verified check after an installed SV.T change. It waits for the updater and its replacer before any archive probe. Repeated versions, failed exits, explicit close, game startup and a 16-step bound prevent accidental repeats. The launcher-only and full client downloads include the new executable and instructions.

## Verification

An initial test read the archive during the handoff and showed version-save errors. An unmodified 3.1.0 control updated from 1.696 to 1.702 and waited. With the final build an independent clean 1.696 copy completed eight updates through the RustyRoad gateway and reached 1.711 in one session. The owner confirmed Start with no errors. Closing the official window left the strip idle. No game login, F10, database edits or Rust client work.

16 coordinator tests, 12 patcher tests and two opt-in checks passed (shared installation and version detection). Verified all ZIP members, both published hashes, the public launcher download and start/end byte ranges of the full client. Installed locally and published both Windows downloads. No service restart needed.

Rebuilt on main at 5f839d9e and repeated all 30 checks successfully. The three disposable launcher test installations were moved to the Windows Recycle Bin.

## Next

Existing players can install the launcher-only ZIP once. Keep the original stock launcher backup.
