# RustyRoad Windows launcher

See [START-HERE.txt](START-HERE.txt) for setup. Build from this directory with the Windows SDK resource compiler and the same SILKROAD_PK2_KEY build variable as the [launcher patcher](../launcher-patcher).

```
cargo build --release --locked --features integrated --bin Silkroad
cargo test --release --locked --features integrated
cargo test --release --locked --manifest-path ../launcher-patcher/Cargo.toml
```

Ship Silkroad.exe, Silkroad.ico and the guide in the small ZIP. The full download also needs a clean Global 1.696 installation with the original launcher saved as RustyRoad-StockLauncher.bak. Keep both artifacts outside Git. Never include machine settings, saved accounts, logs, credentials or previously generated window files.

Silkroad.exe starts the verified original updater as RustyRoad-Update.exe in the same folder. The official window handles notices, updates and the first Start. The strip stays open for extra games. The regular division and port point at RustyRoad. Only an additional game launched with Localhost reads the alternate loopback division and port entries in the same Media.pk2. Use the dedicated local listener on 15778 when the same gateway also owns 15779, otherwise select the standard 15779 entry. Every launch uses the same working directory, display settings and five packs. No changes are made to open archives.

The gateway delivers one bounded patch per check. The strip waits at least 1.2 seconds after each updater exit and checks that its replacer has finished before touching Media.pk2, including exclusive probes. After a successful exit, a changed SV.T version field triggers another verified launch if no game is active. Closing the strip, an unreadable or unchanged version, a cycle or 16 automatic restarts ends the chain. A manual Open updater starts a fresh chain. Keep the strip open through the final check so Start becomes available.

The additional window executables use unique identifiers and are reused. They are generated only after verifying the primary image. Neither the host nor the port is user supplied. The older standalone utility remains a separate build target.

To test, point RR_DISPOSABLE_ROOT at a closed, writable disposable installation containing the new coordinator and stock backup. Run `cargo test --release --locked --features integrated one_installation_for_all_windows -- --ignored`. This modifies the test installation. Check that a second launch with Localhost checked goes to the loopback gateway and a third launch returns to RustyRoad. Validate game updates on a separate installation before publishing.
