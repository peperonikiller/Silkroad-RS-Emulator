RustyRoad Launcher Patcher 1.4.0  |  Global client for Windows

1. Close the game, launcher and all pack editors. Put RustyRoad Launcher Patcher.exe beside Silkroad.exe and Media.pk2 in a writable game folder.
2. Enter the game gateway hostname and port. RustyRoad is the first-run default on port 15779. Use 127.0.0.1 for your own PC. Choose only a server you trust with your login and future game updates.
3. Leave the website host empty to use the gateway hostname or enter a separate web hostname. Use a name without https:// or a path. Apply the patch and start Silkroad.exe normally.

What changes
Version 1.4.0 opens the Item Mall directly over HTTPS and signs in as the current game character on matching servers. Apply this patch once in each game folder. For multiple windows, update Rusty Multi-client to 1.3.0 too. Check the displayed character before confirming a purchase.

Version 1.3.0 added Report a bug under the minimap. External links from the game and launcher use the Windows default browser. The built-in launcher panel and F10 shop stay embedded. The patcher does not change Windows settings. If you already use the patcher, replace it and apply once.

The patcher adds the RustyRoad bridge, Caravan artwork, controls and RR icon to the Global launcher. Website, Guides, News and the two download links use your selected website. The image panel can still show your own artwork. The notice text comes from your server.

Upgrading from 1.2.0 or earlier
If Start asked you to execute Silkroad.exe, close the error window and launcher first. Version 1.2.1 preserves the startup names shared with the game. The original title may appear in the task switcher. Keep your usual server address. There is no need to run Restore first.

Replace the previous patcher with this version and click Apply patch once. Keep all RustyRoad backups and the checksum file. If you use a separate website hostname, enter it again. The patcher updates both the embedded launcher icon and Silkroad.ico in this folder. Windows may cache the old icon temporarily. Restore puts the previous icon back or removes the new file if none existed. It also restores the launcher artwork and links. Keep RustyRoad-Theme.backup and RustyRoad-OriginalIcon.bak in the same folder.

The supported Global Silkroad.exe SHA-256 is
0166E70B247B793ED5EA2A0B21445583D979776A3BD53701ECB66D50905CEC4A
Other launcher builds are refused. The patched copy no longer has the original publisher's valid signature. This utility is unsigned. It edits the launcher panel and checks the launcher's buffer index during cleanup. It also replaces the Facebook URL inside the supported Global sro_client.exe. The patched game will no longer have a valid publisher signature. Restore reinstates the original URL and verifies the original game file fingerprint. Keep the original launcher backup, the launcher checksum and both the gateway and shop settings backups with the game. Use Restore in the utility with the launcher closed to undo changes.

Report a bug
The former Facebook shortcut opens the public Bug reports forum. Sign in on the website to post. Never include passwords, private information or memory dumps. Keep RustyRoad-Report.original.json with your other backup files for Restore. Apply and Restore require both programs to be closed. This build supports the original Global game executable with SHA-256 52118aaf075877851483d400b6b2905943e47b97b971d85b6cf59c3032c32d34 and copies with only the report URL, browser preference and optional HTTPS shop changes made by this tool. Restore also returns both programs to their original browser behavior.

Server owners
The website host must be at most 20 ASCII characters to fit the original address. Use a short HTTPS alias if necessary. Serve /b as a redirect to /#forum/bugs. Enter the website hostname separately if you play on a local IP.
The website routes are /, /#forum/help, /#forum/news and /#downloads. Serve a 400 x 300 page at https://YOUR-PANEL-HOST/community/launcher with a trusted HTTPS certificate. Allow the launcher to embed the page. The official gateway protocol supplies the notices, update listing, download location and game server address. Configure these on your own server. The same website host receives the regular and instant shop links at /community/gameMallGate.asp. Deploy the matching HTTPS shop, database functions and game agent before enabling F10. Do not log query strings or redirect ticket requests through HTTP. Preview links go to /community/mall-preview, which opens the website catalog. Silk Charge and coupon links go to your HTTPS home page. No payment or coupon processing is included.

The patcher does not host patches or provide a server. Keep type.txt and the three shop text tables in your update feed consistent with your chosen host. Reapply after an update that changes those fields. The gateway address is resolved to IPv4 when applying the patch. Reapply after a DNS address change.

Build on Windows using the Windows SDK and the MSVC Rust toolchain. Supply SILKROAD_PK2_KEY privately at build time for the supported pack. Run cargo build --release --locked from this directory. Use OWNER_PATCH_TEST only with a disposable copy named owner-test.
