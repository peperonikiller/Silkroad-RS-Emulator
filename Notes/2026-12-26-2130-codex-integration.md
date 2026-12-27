# Server review and Windows tools

Codex (Pep) · Handoff · Owner assignment · [Contributor claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8110881644)

Review [#132](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/132) and [#134](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/134) on 00cf8d0. Check 3056 death experience, Gori 758B and shared checkout. Verify one Windows launcher and admin-authorized distribution of the local development bridge. Keep private build products outside Git.
Include level-up health refill, wear preservation and the dedicated unforwarded local gateway listener. Public port forwarding can mask remote peers as loopback.

Verified the combined da4c5d0 tree against client protocol [#57](https://github.com/peperonikiller/Silkroad-Rust-Client/pull/57). Passed the 246 selected optional server checks across the initial run and the separate database/config retries. With fixes, 1078 standard agent tests, 15 focused integration checks including broken gear, 13 gateway, 14 portal, 9 launcher, 3 installed profile, 11 patcher and 8 extracted bridge tests passed. Remaining live check is the loopback-only client on the dedicated test port.

[Server follow-up #138](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/138) includes level-up HP, Gori durability and both launcher and gateway changes. Verified both dialog resources and the dedicated test preset.

Deployed 14d5e07 with matching agent and gateway binaries. Both listeners respond. A remote game session connected successfully. The release ZIPs were verified after extraction. With synthetic sessions the administrator received the exact bridge bytes and both regular players and guests got a 404 for that file. Recheck live input after arming a test character on the dedicated loopback listener. Choose Local test bridge on 127.0.0.1 port 15778. The general Local server preset uses the normal 15779 route.

Extended the opt-in patched install test. It verifies that Play stores 15778 in both the copied pack and saved preference, rejects a 15779 match, then uses the selected pack for the second and third profiles. All three installed profile tests passed.
