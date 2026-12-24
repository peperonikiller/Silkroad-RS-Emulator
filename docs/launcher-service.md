# Launcher service

This Rust launcher companion publishes five client archives, registers accounts and relays remote Rust sign-ins to the local gateway. The official 1.696 client continues to use the native game sockets.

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

## Remote sign-in

1. Run the launcher service on the gateway machine. Set `SILKROAD_LAUNCHER_GATEWAY_PORT` only if the local gateway uses a port other than 15779. The relay can reach only 127.0.0.1. It cannot select a destination from a request.
2. Add `POST /v1/login` to the HTTPS proxy allowlist alongside registration. Keep the internal launcher port private. Disable request and response body logging, caching and automatic retries. Reload the proxy and update the launcher service before sharing new builds. Existing installations need no schema change for this route.
3. Verify that an invalid test account produces HTTP 401 with no body. On a test account with valid credentials, confirm that the character roster loads, then disconnect. A missing route, invalid certificate or redirect must fail without retrying credentials on the game socket.

The Rust client still discovers shards on the selected gateway. For remote login it sends the account, password and chosen shard ID in a JSON body over HTTPS. The relay opens a fresh encrypted game connection to the local gateway and sends 0x610A. The gateway verifies the existing password hash, checks the account and reserves the shard. A second-factor challenge cannot issue a reservation through this route. Accounts requiring a passcode should use the official client.

Only the single-use session ID comes back on success, with `Cache-Control: no-store`. The Rust client sends it in encrypted 0x6103 to the configured game agent with an empty password field. Numeric loopback profiles use the encrypted game login directly. The HTTPS change covers the updated Rust client's remote password. It does not wrap the official client, older builds or general game traffic in TLS.

The service caps login requests at 1 KiB, four concurrent attempts and 60 attempts per minute per process. A busy service responds with 429, an already connected account with 409, and an unavailable gateway or shard with a 5xx status. The proxy should enforce per-source limits for public deployments.

The gateway limits wrong passwords per source address and per account and source address. It never locks an account for every address. Loopback is exempt, because all HTTPS sign-ins arrive from this service and one guesser would lock out everyone. Do not put a plain TCP proxy on loopback in front of the public gateway port, since that would also bypass the limit. Passcodes are limited per account. The optional `[login-control]` and `[passcode-control]` tables in `configs/gateway_server.toml` change the defaults.

An account has one reservation or session per shard. A new sign-in replaces an unused reservation and closes a running session, then waits up to three seconds for it. The 409 status means that the old session has not closed yet. Signing in again shortly afterwards works.

## Verification

- `cargo test --locked -p silkroad-launcher --features service` tests the pack index, invalid inputs, changed publication, added files, stale requests and sign-in against a loopback gateway. The tests cover success, wrong credentials, second-factor challenges, absent encryption and request limits.
- `cargo test --locked -p silkroad-launcher --features service registration_http -- --ignored` uses a local database and a temporary users table. This checks a successful insert, rejected email, duplicate username and gateway-compatible password hash.
- In the sibling Rust client, run `cargo test --locked --bin silkroad-rust-client fresh_install_repair_and_resume -- --ignored` with the local service running and space for a disposable installation.
