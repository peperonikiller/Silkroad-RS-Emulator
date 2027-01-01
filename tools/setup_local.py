"""Generate local-only service settings once. Existing files are never overwritten."""
import argparse
import json
import secrets
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--db-port", default=55432, type=int)
    args = parser.parse_args()
    if not 1024 <= args.db_port <= 65535:
        parser.error("Choose a database port between 1024 and 65535")
    create(args.db_port)


def create(db_port, data_dir=None, project=None):
    values = {
        "__DB_PASSWORD__": secrets.token_hex(24),
        "__DB_PORT__": str(db_port),
        "__CLUSTER_SECRET__": secrets.token_hex(32),
        "__ADMIN_TOKEN__": secrets.token_hex(32),
    }
    templates = ROOT / "config-templates"
    outputs = {
        ROOT / ".env": (
            "POSTGRES_PASSWORD=__DB_PASSWORD__\n"
            "DB_PORT=__DB_PORT__\n"
            "DATABASE_URL=postgresql://skrillax:__DB_PASSWORD__@127.0.0.1:__DB_PORT__/skrillax\n"
        )
    }
    for path in templates.rglob("*.toml"):
        outputs[ROOT / "configs" / path.relative_to(templates)] = path.read_text(encoding="utf-8")
    if project:
        outputs[ROOT / ".env"] += f"COMPOSE_PROJECT_NAME={project}\n"
    if data_dir:
        agent = ROOT / "configs/agent_server.toml"
        outputs[agent] = outputs[agent].replace(
            'data-location = "./Silkroad"',
            "data-location = " + json.dumps(data_dir.as_posix(), ensure_ascii=False),
        )
    required = {"agent_server.toml", "gateway_server.toml", "battlefields.toml",
                "cluster/shard.toml", "cluster/gameserver_1.toml", "cluster/gameserver_2.toml"}
    for name in sorted(required):
        if ROOT / "configs" / name not in outputs:
            raise SystemExit(f"Missing configuration template: {name}")
    for path in outputs:
        if path.exists():
            raise SystemExit(f"Keeping existing {path.name}. Setup is only needed on a fresh clone.")
    for path, data in outputs.items():
        for key, value in values.items():
            data = data.replace(key, value)
        path.parent.mkdir(parents=True, exist_ok=True)
        with path.open("x", encoding="utf-8", newline="\n") as output:
            output.write(data)
        path.chmod(0o600)
    print(f"Created local configuration for PostgreSQL on loopback port {db_port}")


if __name__ == "__main__":
    main()
