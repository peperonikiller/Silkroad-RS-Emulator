RustyRoad Launcher Patcher 1.0.0  |  Global client for Windows

1. Close the game, launcher and all pack editors. Put RustyRoad Launcher Patcher.exe beside Silkroad.exe and Media.pk2 in a writable game folder.
2. Enter the game gateway hostname and port. The first-run default is pepmedia.duckdns.org on port 15779. Use 127.0.0.1 for your own PC. Choose only a server you trust with your login and future game updates.
3. Leave the panel host empty to use the gateway hostname or enter a separate web hostname. Use a name without https:// or a path. Apply the patch and start Silkroad.exe normally.

The supported Global Silkroad.exe SHA-256 is
0166E70B247B793ED5EA2A0B21445583D979776A3BD53701ECB66D50905CEC4A
Other launcher builds are refused. The patched copy no longer has the original publisher's valid signature. This utility is unsigned. It edits the launcher panel and checks the launcher's buffer index during cleanup. It leaves sro_client.exe alone. Keep the original launcher backup, the launcher checksum and the small gateway settings backup with the game. Use Restore in the utility with the launcher closed to undo changes.

Server owners
Serve a 400 x 300 page at https://YOUR-PANEL-HOST/community/launcher with a trusted HTTPS certificate. Allow the launcher to embed the page. The official gateway protocol supplies the notices, update listing, download location and game server address. Configure these on your own server. The patcher does not host patches, provide a server, or change in-game shop links. The gateway address is resolved to IPv4 when applying the patch. Reapply after a DNS address change.

Build on Windows using the Windows SDK and the MSVC Rust toolchain. Supply SILKROAD_PK2_KEY privately at build time for the supported pack. Run cargo build --release --locked from this directory. Use OWNER_PATCH_TEST only with a disposable copy named owner-test.
