"""Build and supervise a local Windows server. Run from Start-RustyRoad.cmd."""
import argparse
import contextlib
import http.client
import json
import os
from pathlib import Path
import secrets
import shutil
import socket
import subprocess
import sys
import time
import tomllib

import setup_local

ROOT = setup_local.ROOT
HOST = "127.0.0.1"
PACKS = ("Media.pk2", "Data.pk2", "Map.pk2", "Particles.pk2")
CONFIGS = ("agent_server.toml", "gateway_server.toml", "cluster/shard.toml",
           "cluster/gameserver_1.toml", "cluster/gameserver_2.toml")


def environment():
    # Do not inherit credentials, cluster overrides or a different Compose project.
    return {k: v for k, v in os.environ.items()
            if k.upper() not in ("DATABASE_URL", "DB_PORT", "SQLX_OFFLINE", "SQLX_OFFLINE_DIR")
            and not k.upper().startswith(("SR_", "SKRILLAX_", "SILKROAD_", "COMPOSE_", "POSTGRES_"))}


def require_tools(env):
    for tool, install in (("cargo", "Rust stable MSVC with Visual Studio C++ Build Tools and Windows SDK"),
                          ("docker", "Docker Desktop with Compose")):
        if not shutil.which(tool):
            raise RuntimeError(f"Install {install}, then reopen this launcher.")
    subprocess.run(["docker", "compose", "version"], check=True, env=env)
    host = env.get("DOCKER_HOST") or subprocess.check_output(
        ["docker", "context", "inspect", "--format", "{{.Endpoints.docker.Host}}"],
        env=env, text=True).strip()
    if not host.startswith(("npipe://", "unix://")):
        raise RuntimeError("Select a local Docker Desktop context first.")
    if subprocess.run(["docker", "info"], env=env, stdout=subprocess.DEVNULL,
                      stderr=subprocess.DEVNULL).returncode:
        print("Starting Docker Desktop ...")
        if subprocess.run(["docker", "desktop", "start"], env=env, timeout=180).returncode:
            raise RuntimeError("Start Docker Desktop in Linux container mode and wait for the engine.")


def check_packs(directory, names=PACKS):
    missing = [name for name in names if not (directory / name).is_file()
               or not (directory / name).stat().st_size]
    if missing:
        raise RuntimeError(f"Missing or empty in {directory}: {', '.join(missing)}")


def choose_directory():
    print("Choose your iSRO 1.696 game folder containing the PK2 files.")
    try:
        import tkinter
        from tkinter import filedialog
    except ImportError:
        answer = input("Game folder: ").strip().strip('"')
    else:
        window = tkinter.Tk()
        window.withdraw()
        try:
            answer = filedialog.askdirectory(parent=window, mustexist=True,
                                             title="RustyRoad - Choose your iSRO 1.696 game folder")
        finally:
            window.destroy()
    if not answer:
        raise RuntimeError("No game folder selected. No settings were created.")
    return Path(answer).resolve()


def check_port(port):
    if not isinstance(port, int) or not 1024 <= port <= 65535:
        raise RuntimeError(f"Invalid local port {port}")
    with socket.socket() as probe:
        if hasattr(socket, "SO_EXCLUSIVEADDRUSE"):
            probe.setsockopt(socket.SOL_SOCKET, socket.SO_EXCLUSIVEADDRUSE, 1)
        try:
            probe.bind((HOST, port))
        except OSError:
            raise RuntimeError(f"Port {port} is busy or unavailable. Is the server already running?") from None


def setup(data_dir, db_port):
    paths = [ROOT / "configs" / name for name in CONFIGS]
    settings = [ROOT / ".env", *paths]
    if any(p.exists() for p in settings):
        if not all(p.is_file() for p in settings):
            raise RuntimeError("Incomplete setup. Restore the matching .env and configs. Nothing overwritten.")
        if data_dir or db_port is not None:
            raise RuntimeError("First-run options cannot replace existing settings.")
        print("Reusing the existing local configuration.")
    else:
        folder = data_dir or ROOT / "Silkroad"
        if not data_dir and not all((folder / name).is_file() for name in PACKS):
            folder = choose_directory()
        check_packs(folder)
        port = 55432 if db_port is None else db_port
        check_port(port)
        setup_local.create(port, None if folder == ROOT / "Silkroad" else folder.resolve(),
                           "rustyroad-" + secrets.token_hex(8))
    dotenv = dict(line.split("=", 1) for line in settings[0].read_text(encoding="utf-8").splitlines()
                  if "=" in line and not line.startswith("#"))
    try:
        configs = [tomllib.loads(path.read_text(encoding="utf-8")) for path in paths]
    except tomllib.TOMLDecodeError:
        raise RuntimeError("Check the TOML syntax in configs. Existing settings were kept.") from None
    agent, gateway, shard, game, _ = configs
    port = int(dotenv["DB_PORT"])
    password = dotenv["POSTGRES_PASSWORD"]
    url = f"postgresql://skrillax:{password}@{HOST}:{port}/skrillax"
    if not password or dotenv["DATABASE_URL"] != url or shard["database_url"] != url:
        raise RuntimeError("Restore matching database settings in .env and the shard configuration.")
    for config in (agent, gateway):
        db = config["database"]
        if (db["host"], db["port"], db["user"], db["password"], db["database"]) != (
                HOST, port, "skrillax", password, "skrillax"):
            raise RuntimeError("Database settings differ between .env and the service configurations.")
    if game["shard_addr"] != shard["cluster_listen_addr"] or game["cluster_secret"] != shard["cluster_secret"]:
        raise RuntimeError("Game server and shard connection settings must match.")
    folder = ROOT / agent["game"]["data-location"]
    check_packs(folder)
    packs = ROOT / "launcher-packs"
    if not packs.exists():
        packs = folder
    check_packs(packs)
    if not (packs / "Music.pk2").is_file():
        print("Music.pk2 is missing. The Rust launcher needs all five archives for downloads.")
    return dotenv, agent, gateway, shard, game, packs


def services(agent, gateway, shard, game, launcher_port):
    def local_port(address):
        host, _, port = address.rpartition(":")
        if host != HOST:
            raise RuntimeError("One-click setup supports loopback addresses only (127.0.0.1).")
        return int(port)
    if any(addr != HOST for addr in (agent["listen-address"], agent["rpc-listen-address"],
                                     agent["rpc-address"], gateway["listen-address"])):
        raise RuntimeError("One-click setup is for local servers only.")
    if agent["external-address"] != f"{HOST}:{agent['listen-port']}":
        raise RuntimeError("The advertised game address must match the local listener.")
    return [
        ("shard", [local_port(shard["cluster_listen_addr"]), local_port(shard["admin_listen_addr"])]),
        ("gameserver", [local_port(game["agent_ingress_addr"])]),
        ("gateway", [gateway["listen-port"]]),
        ("agent", [agent["listen-port"], agent["rpc-port"]]),
        ("launcher-service", [launcher_port]),
    ]


def ready(port):
    with contextlib.closing(http.client.HTTPConnection(HOST, port, timeout=2)) as conn:
        conn.request("GET", "/status")
        response = conn.getresponse()
        return response.status == 200 and json.load(response).get("healthy") is True


def listening_ports(pid):
    # Opening a game socket as a probe triggers a failed handshake. Check the
    # owning PID instead. The state column is localized on non-English Windows.
    netstat = Path(os.environ["SystemRoot"]) / "System32/netstat.exe"
    rows = subprocess.check_output([netstat, "-ano", "-p", "TCP"]).decode("ascii", "ignore")
    ports = set()
    for line in rows.splitlines():
        fields = line.split()
        if (len(fields) >= 5 and fields[0] == "TCP" and fields[-1] == str(pid)
                and fields[2] == "0.0.0.0:0" and fields[1].startswith(HOST + ":")):
            ports.add(int(fields[1].split(":")[1]))
    return ports


def wait_for_service(name, child, ports, log, timeout=240):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        if child.poll() is not None:
            raise RuntimeError(f"{name} exited with code {child.returncode}. See {log}")
        try:
            if listening_ports(child.pid).issuperset(ports) and (name != "agent" or ready(ports[-1])):
                return
        except (OSError, http.client.HTTPException):
            pass
        time.sleep(0.5)
    raise RuntimeError(f"Timed out waiting for {name}. See {log}")


def shutdown(children):
    print("Stopping this run's services. Please wait for player saves.")
    for name, child in reversed(children):
        if child.poll() is not None:
            continue
        if name in ("agent", "gateway"):
            # The managed server shuts down on EOF and drains pending player saves.
            child.stdin.close()
            child.wait()
        else:
            child.terminate()
            child.wait()
    print("Game services stopped. The local PostgreSQL volume and settings are preserved.")


def stop_requested():
    import msvcrt

    return msvcrt.kbhit() and msvcrt.getwch() == "\r"


def supervise(plan, binaries, env):
    logs = ROOT / "target" / "local-server"
    logs.mkdir(parents=True, exist_ok=True)
    children = []
    try:
        for name, ports in plan:
            log = logs / f"{name}.log"
            print(f"Starting {name} on {ports} ...")
            with log.open("wb") as out:
                proc = subprocess.Popen([binaries / f"silkroad-{name}.exe"], cwd=ROOT, env=env,
                                        stdin=subprocess.PIPE, stdout=out, stderr=subprocess.STDOUT,
                                        creationflags=subprocess.CREATE_NEW_PROCESS_GROUP)
            children.append((name, proc))
            wait_for_service(name, proc, ports, log)
        print(f"RustyRoad is ready. Gateway {HOST}:{env['SILKROAD_LAUNCHER_GATEWAY_PORT']}")
        print(f"Status http://{HOST}:{dict(plan)['agent'][-1]}/status")
        print(f"Local logs: {logs}")
        print("Choose Rusty (Local) in the Rust launcher to play on this PC.")
        print("Keep this window open. Press Enter to stop the server safely.")
        while not stop_requested():
            for name, child in children:
                if child.poll() is not None:
                    raise RuntimeError(f"{name} stopped unexpectedly. See {logs / (name + '.log')}")
            time.sleep(0.25)
    finally:
        if children:
            shutdown(children)


def build(env):
    target = Path(env.get("CARGO_TARGET_DIR", ROOT / "target")).resolve()
    log = ROOT / "target/local-server/build.log"
    command = ["cargo", "build", "--locked", "--features", "silkroad-launcher/service",
               "--target-dir", target]
    print(f"Building server and launcher service. First build may take a while. Log: {log}")
    with log.open("wb") as out, subprocess.Popen(
        command, env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT
    ) as cargo:
        for line in cargo.stdout:
            out.write(line)
            if line.lstrip().startswith((b"Compiling ", b"Finished ", b"error")):
                print(line.decode("utf-8", errors="replace").strip())
        if cargo.wait():
            raise RuntimeError(f"Build failed. Check the Rust MSVC and C++ tools and see {log}")
    return target / "debug"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--data-dir", type=Path, help="First run only. Folder containing game archives.")
    parser.add_argument("--db-port", type=int, help="First run only. PostgreSQL port (default 55432).")
    parser.add_argument("--launcher-port", type=int, default=15781)
    args = parser.parse_args()
    os.chdir(ROOT)
    env = environment()
    print("RustyRoad local server | Checking tools and settings")
    require_tools(env)
    dotenv, agent, gateway, shard, game, packs = setup(args.data_dir, args.db_port)
    plan = services(agent, gateway, shard, game, args.launcher_port)
    used = {int(dotenv["DB_PORT"])}
    for _, ports in plan:
        for port in ports:
            if port in used:
                raise RuntimeError(f"Duplicate service port {port}.")
            check_port(port)
            used.add(port)
    binaries = build(env)
    print("Starting local PostgreSQL and waiting for readiness ...")
    subprocess.run(["docker", "compose", "--env-file", ".env", "-f", "compose.yaml",
                    "up", "-d", "--wait", "--wait-timeout", "120", "db"], check=True, env=env)
    print("Applying outstanding database migrations ...")
    subprocess.run([binaries / "silkroad-migrate.exe"], check=True, env=env)
    env.update(DATABASE_URL=dotenv["DATABASE_URL"], SKRILLAX_SMC_CHILD="1",
               SILKROAD_LAUNCHER_PACKS=str(packs), SILKROAD_LAUNCHER_PORT=str(args.launcher_port),
               SILKROAD_LAUNCHER_GATEWAY_PORT=str(gateway["listen-port"]))
    supervise(plan, binaries, env)


@contextlib.contextmanager
def launch_lock():
    import msvcrt

    path = ROOT / "target/local-server/setup.lock"
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("a+b") as lock:
        lock.seek(0)
        try:
            msvcrt.locking(lock.fileno(), msvcrt.LK_NBLCK, 1)
        except OSError:
            raise RuntimeError("RustyRoad setup or the server is already running in this folder.") from None
        yield


if __name__ == "__main__":
    try:
        with launch_lock():
            main()
    except KeyboardInterrupt:
        sys.exit("Server launch interrupted.")
    except (OSError, RuntimeError, subprocess.SubprocessError, KeyError, ValueError) as error:
        sys.exit(f"RustyRoad could not continue. {error}")
