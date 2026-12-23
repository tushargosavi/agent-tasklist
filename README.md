# Tasklist (`tl`)

A lightweight, Rust-based task management server and CLI designed for AI-assisted software development (modeled after `bd` / beads).

- **`tl-server`** — Async REST API server (`axum` + `sqlx` + SQLite WAL) with Bearer token authentication, atomic task claiming, dependency cycle detection, and an unblocked `ready` queue.
- **`tl`** (`tl-cli`) — Fast, memorable CLI for humans and AI agents with `.tl.toml` per-repo project discovery, automatic git commit detection, pretty tables, and `--json` output.
- **`tl-core`** — Shared domain models, DTOs, and validation.

---

## 1. Build & Install

Requires Rust 1.80+ (`cargo`).

### Build release binaries
```bash
cargo build --release
```
Binaries are produced at:
- `target/release/tl-server`
- `target/release/tl`

### Install into your `$PATH` (`~/.cargo/bin`)
```bash
cargo install --path crates/tl-server
cargo install --path crates/tl-cli
```

---

## 2. Running & Deploying `tl-server`

### Quick local start
```bash
tl-server \
  --bind 127.0.0.1:8080 \
  --db ./tasklist.db \
  --token "your-secret-token"
```

If `--token` (and `TL_API_TOKEN`) is omitted, `tl-server` generates an ephemeral random token on startup and prints it once to `stderr`.

### Server Configuration (CLI flags / Environment Variables)

| Flag | Env Var | Default | Description |
| :--- | :--- | :--- | :--- |
| `--bind` | `TL_BIND` | `127.0.0.1:8080` | Listen address (`ip:port`) |
| `--db` | `TL_DB` | `tasklist.db` | Path to SQLite database file (created automatically with migrations) |
| `--token` | `TL_API_TOKEN` | *(auto-generated)* | Static Bearer API token required for `/api/v1/*` |
| — | `RUST_LOG` | `info` | Tracing log filter (e.g. `info,tl_server=debug`) |

Verify the server is healthy (unauthenticated endpoint):
```bash
curl http://127.0.0.1:8080/health
# {"status":"ok","version":"0.1.0"}
```

### Deploying with `systemd` (Linux)

1. Copy the release binary to `/usr/local/bin/tl-server` and create a data directory:
   ```bash
   sudo install -m 0755 target/release/tl-server /usr/local/bin/tl-server
   sudo useradd --system --home /var/lib/tasklist --shell /usr/sbin/nologin tasklist
   sudo mkdir -p /var/lib/tasklist
   sudo chown tasklist:tasklist /var/lib/tasklist
   ```

2. Create `/etc/tasklist.env` (locked down to `0600`):
   ```ini
   TL_BIND=127.0.0.1:8080
   TL_DB=/var/lib/tasklist/tasklist.db
   TL_API_TOKEN=replace-with-a-long-random-token
   RUST_LOG=info
   ```
   ```bash
   sudo chmod 0600 /etc/tasklist.env
   sudo chown tasklist:tasklist /etc/tasklist.env
   ```

3. Create `/etc/systemd/system/tl-server.service`:
   ```ini
   [Unit]
   Description=Tasklist REST API Server
   After=network.target

   [Service]
   Type=simple
   User=tasklist
   Group=tasklist
   EnvironmentFile=/etc/tasklist.env
   ExecStart=/usr/local/bin/tl-server
   Restart=on-failure
   RestartSec=3

   [Install]
   WantedBy=multi-user.target
   ```

4. Enable and start:
   ```bash
   sudo systemctl daemon-reload
   sudo systemctl enable --now tl-server
   sudo systemctl status tl-server
   ```

5. **TLS / Reverse Proxy**: Bind `tl-server` to `127.0.0.1:8080` and terminate HTTPS with Caddy or Nginx so Bearer tokens are always encrypted in transit. Example Caddyfile:
   ```caddyfile
   tasks.example.com {
       reverse_proxy 127.0.0.1:8080
   }
   ```

6. **Backups**: SQLite runs in WAL mode. Back up safely with:
   ```bash
   sqlite3 /var/lib/tasklist/tasklist.db ".backup '/var/backups/tasklist.db'"
   ```

---

## 3. Configuring `tl` CLI

### One-time global setup
Store your server URL, API token, and default author/agent identity in your user config (`~/Library/Application Support/tl/config.toml` on macOS, `~/.config/tl/config.toml` on Linux):

```bash
tl config set \
  --server http://127.0.0.1:8080 \
  --token "your-secret-token" \
  --author "agent-1"
```

### Per-project configuration (`.tl.toml`)
Inside each repository, initialize or bind a project:

```bash
# Create project on the server and write .tl.toml in the current directory
tl init my-app --prefix app --name "My App"

# Or bind an existing project to the current directory
tl project use my-app
```

`tl` walks up parent directories to find `.tl.toml` (just like Git finds `.git`), so working across multiple projects is automatic as you `cd` between repos. Keep your `token` in global config or `TL_API_TOKEN` so `.tl.toml` stays safe to commit.

### Configuration Precedence (highest → lowest)
1. CLI flags: `--server`, `--token`, `-P / --project`, `--author`
2. Environment variables: `TL_SERVER_URL`, `TL_API_TOKEN`, `TL_PROJECT`, `TL_AUTHOR`
3. Directory-local `.tl.toml` (`project`, `server`)
4. Global config file (`server`, `token`, `author`, optional fallback `project`)

Inspect the currently resolved settings at any time:
```bash
tl config show
```

---

## 4. Using `tl`

### Projects
```bash
tl init <slug> [--name "Display Name"] [--prefix tl] [-d "Description"]
tl project list
tl project create <slug> [--prefix tl]
tl project use <slug>
tl project delete <slug>
```

### Creating & Inspecting Issues
- **Issue types**: `task` (default), `bug`, `feature`, `epic`, `chore`, `docs`, `question`, or any custom string (e.g., `-t spike`).
- **Priority**: `0` (Critical / P0) through `5` (Backlog / P5), default `2`.
- **States**: `open`, `processing`, `review`, `done`, `closed`.

```bash
# Quick create
tl create "Improve performance of sql parser"

# With metadata & dependencies
tl create "Fix connection pool deadlock" \
  -t bug -p 0 \
  -d "Reproduces under 100 concurrent readers" \
  --tag db --tag concurrency \
  --parent app-1 \
  --blocked-by app-4

# Show full details (description, relations, commits, session logs)
tl show app-2
```

### Listing & Picking Work
```bash
# List active issues (excludes done/closed by default)
tl list
tl list --all
tl list -s review -t bug --tag db -p 0..2
tl list --mine
tl list --unassigned -q "parser"

# Show next actionable issues: open, unassigned, and not blocked by unfinished issues
tl ready
tl ready -n 3 -t task --tag backend
```

### Claiming & State Transitions
```bash
# Atomically claim (fails with 409 Conflict if another agent claimed it first)
tl claim app-2
tl claim app-2 --as worker-2

# Release claim & move back to 'open' (aliases: release, remove-claim)
tl unclaim app-2

# Change state directly
tl state app-2 review
tl state app-2 processing

# Shortcuts
tl done app-2
tl close app-2
tl reopen app-2

# Update fields & tags
tl update app-2 -p 1 --title "New title" --add-tag urgent --rm-tag wip
```

### Relations, Session Logs & Git Commits
```bash
# Dependencies & hierarchy (cycle-checked for parent and blocked-by)
tl link app-5 --blocked-by app-2
tl link app-5 --parent app-1
tl unlink app-5 --blocked-by app-2

# Append an audit/progress log entry
tl log app-2 "Benchmarked tokenizer; reduced allocations by 40%"

# Link current git HEAD commit, branch, and subject automatically
tl commit app-2

# Or specify explicitly
tl commit app-2 a1b2c3d --branch feat/fast-parser -m "Optimize tokenizer"
```

### AI Agent Workflow (`--json`)
Every command supports `--json` for reliable machine-readable output:

```bash
# 1. Pick the highest-priority unblocked task
tl ready -n 1 --json

# 2. Atomically claim it
tl claim app-2 --as claude-1 --json

# 3. Record progress and commits
tl log app-2 "Implemented streaming tokenizer and added benchmarks" --json
tl commit app-2 --json

# 4. Move to review or done
tl state app-2 review --json
tl done app-2 --json
```

---

## 5. REST API Reference

All `/api/v1/*` endpoints require `Authorization: Bearer <token>`.

| Method | Endpoint | Description |
| :--- | :--- | :--- |
| `GET` | `/health` | Health check (unauthenticated) |
| `POST` | `/api/v1/projects` | Create project |
| `GET` | `/api/v1/projects` | List projects |
| `GET` | `/api/v1/projects/{project}` | Get project |
| `DELETE` | `/api/v1/projects/{project}` | Delete project |
| `POST` | `/api/v1/projects/{project}/issues` | Create issue |
| `GET` | `/api/v1/projects/{project}/issues` | List & filter issues |
| `GET` | `/api/v1/projects/{project}/issues/ready` | List ready unblocked issues |
| `GET` | `/api/v1/issues/{id}` | Get full issue detail |
| `PATCH` | `/api/v1/issues/{id}` | Partial update |
| `DELETE` | `/api/v1/issues/{id}` | Delete issue |
| `POST` | `/api/v1/issues/{id}/claim` | Atomically claim issue |
| `POST` | `/api/v1/issues/{id}/unclaim` | Release claim |
| `POST` | `/api/v1/issues/{id}/relations` | Add relation |
| `DELETE` | `/api/v1/issues/{id}/relations` | Remove relation |
| `POST` | `/api/v1/issues/{id}/logs` | Append session log |
| `POST` | `/api/v1/issues/{id}/commits` | Link git commit |

---

## 6. Development & Testing

```bash
# Run all unit and integration tests
cargo test
```
