# Launcher service

This Rust launcher companion publishes the five client archives and registers accounts against the existing gateway database. The official 1.696 game sockets and login packets are unchanged. The official launcher does not use this API.

## Local setup

1. Apply the database migrations with `cargo run --locked -p silkroad-migrate`. The new nullable email column leaves earlier accounts valid.
2. Put a compatible, distributable client set in the ignored directory `launcher-packs/`. Use Media.pk2, Data.pk2, Map.pk2, Particles.pk2 and Music.pk2. Keep server-only configuration and private data out of the published archives. The server's own game data directory may contain different files.
3. From the project root, start `cargo run --locked -p silkroad-launcher --features service --bin silkroad-launcher-service`. It uses DATABASE_URL from the environment or .env. SILKROAD_LAUNCHER_PACKS selects another directory. SILKROAD_LAUNCHER_PORT defaults to 15781 on 127.0.0.1.
4. Run `Invoke-RestMethod http://127.0.0.1:15781/v1/manifest`. The first request indexes all five archives. Check the names, sizes and SHA-256 hashes.

## Publish an update

Build the replacement archive outside the publication directory. Publish the completed file by atomic replacement with a new modification time. To publish a coordinated change across archives, stage a complete version in a new directory, then switch SILKROAD_LAUNCHER_PACKS and restart the launcher service. Check the new manifest before inviting players. Keep the old set for rollback.

The service holds an idle launcher's generation request for up to 30 seconds and signals a changed release. It also refreshes metadata on manifest requests. The client checks every archive before sign-in. It can resume a full download, or request only the changed payloads and PK2 directory data. The index uses file boundaries and splits large files into sections of at most 4 MiB. Batch requests are limited to 1024 sections and 8 MiB. Old generation URLs fail on changed sources. The client checks the complete size and digest before selecting a file. Players already in the world retain the current generation.

## Remote connections

Keep the service on loopback. Put an HTTPS reverse proxy on the game hostname. For the default gateway the launcher connects to HTTPS 443. For a custom gateway port use HTTPS on the gateway port plus two. Forward only /v1/* to 127.0.0.1:15781, allow POST and long responses, and avoid buffering or caching the manifest. Allow enough time for initial indexing and multi-gigabyte transfers. The two game connections use TCP 15779 and 15780. The Rust client uses its configured game address even when the gateway reports loopback. Port 12989 is optional for latency display.

Use a trusted network or restrict access to invited players. The pack endpoints serve files before login. The registration endpoint accepts username, password and email, validates them and stores a bcrypt password hash. It does not verify ownership of the address. Never log request bodies or forward database, cluster or administration ports. A gateway without the companion service cannot install or validate packs for this launcher.

## Verification

- `cargo test --locked -p silkroad-launcher --features service` tests the pack index, invalid inputs, changed publication, added files and stale requests.
- `cargo test --locked -p silkroad-launcher --features service registration_http -- --ignored` uses a local database and a temporary users table. This checks a successful insert, rejected email, duplicate username and gateway-compatible password hash.
- In the sibling Rust client, run `cargo test --locked --bin silkroad-rust-client fresh_install_repair_and_resume -- --ignored` with the local service running and space for a disposable installation.
