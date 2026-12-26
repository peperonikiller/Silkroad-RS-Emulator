# Native launcher updates

The stock launcher requests a version check (6100, SR_Client). In 1.696 the A100 update branch reads an address, port, target version, a continuation list of file IDs, names, folders, sizes and archive flags, and a final CDN URL. The CDN reader appends the folder and file. It reads a 32-bit little-endian output size, a zero filter byte and an LZMA-alone stream with an explicit 64-bit length. The first path component on the wire is the logical mount (`media`, `data`, `map`, `music` or `particles`). The index and files on disk retain the `.pk2` suffix. Using `media.pk2` in the packet can cause a version-only update even when both downloads succeed. Only packed data is offered. No executable replacement, deletions or arbitrary disk paths.

This mechanism distributes selected changes by version. It does not inventory each player's archives. It is separate from the Rust launcher manifest and the built-in notice feed. With no patch section the gateway retains its existing behavior. Configure only after testing against a disposable game installation. A gateway configured for a release rejects old versions if the files are missing. Test that the stock launcher applies the files, reports the new version on the next launch and can still log in before promoting the release.

1. Build with `cargo build --locked -p silkroad-data --example launcher_pack`. Set SILKROAD_PK2_KEY privately in the packaging environment. Choose a new version and list **all** changed entries since the oldest supported version, including applicable version metadata. Use only files you can distribute.
2. Run, for example, `python tools/launcher-release.py target/debug/examples/launcher_pack.exe PACK_DIRECTORY SERVER_ROOT/launcher-patches 697 media.pk2/launcher/reflinkurl.txt`. This example tests a single file. It does not by itself constitute a version upgrade. The tool creates a new directory and refuses to overwrite an existing version. Do not commit generated files.
3. Serve the same directory from the community service under its server root. Check the bytes returned from `https://example.org/community/patch/697/media/launcher/reflinkurl.txt`. Keep version directories immutable. Never publish credentials, account data or entire pack directories.
4. On a test gateway add this configuration and restart the gateway. The directory is the absolute path to the same launcher-patches folder. The HTTPS origin must have a valid certificate on port 443.

```toml
[patch]
remote-url = "https://example.org/community/patch"
dir = "D:/Server/launcher-patches"
minimum-client-version = 696
expected-client-version = 697
loopback-only = true
```

With `loopback-only = true`, only requests from the gateway host over loopback receive the offer. Other peers are reported current. Test via `cargo run --locked -p silkroad-gateway --example local_update_check -- 696 697` on port 15779. Separately run the official launcher and check the actual installed contents of every changed entry. For a broader rollout, check compatibility with other clients using the same module name and explicitly set `loopback-only = false` (the default). Clients that already recorded an incomplete release need a higher version.

A release contains at most 512 entries, each up to 64 MiB unpacked. Use simple ASCII names and lowercase archive names. Remove the patch section and restart to restore the previous accept-all behavior. This does not undo files already installed on a client.
