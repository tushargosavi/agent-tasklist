pub const AGENTS_MD_PROMPT: &str = r##"## Issue Management (`tl`)

This repository tracks work with the `tl` (Tasklist) CLI. Project context is auto-discovered from `.tl.toml` in the repo root; server URL, API token, and agent identity come from global config (`~/.config/tl/config.toml`) or environment variables (`TL_SERVER_URL`, `TL_API_TOKEN`, `TL_AUTHOR`). Never commit API tokens to `.tl.toml`.

Use `--json` whenever you need structured output.

### Standard Workflow

1. **Find work**
   - Check for any in-progress work assigned to you first:
     ```bash
     tl list --mine --json
     ```
   - Pick the highest-priority unblocked, unassigned issue:
     ```bash
     tl ready -n 5 --json
     tl ready --meta component=parser --json   # optional metadata filter
     ```
   - Inspect full context (description, relations, metadata, PR, commits, sessions, logs) before starting:
     ```bash
     tl show <id> --json
     ```

2. **Claim before editing**
   - Atomically claim the issue to move it to `processing`:
     ```bash
     tl claim <id> --json
     ```
   - If `claim` returns a conflict (`409`), another agent took it—pick the next item from `tl ready`.
   - If you cannot finish or get blocked, release the claim so others can pick it up:
     ```bash
     tl unclaim <id>
     ```

3. **Record progress, commits, PRs, metadata & sessions**
   - Log key findings, decisions, or blockers while working:
     ```bash
     tl log <id> "Root cause identified in parser; adding regression test"
     ```
   - After committing code, link the commit (auto-detects current `HEAD`, branch, and subject):
     ```bash
     tl commit <id>
     ```
   - If a pull request is opened, attach its ID and URL:
     ```bash
     tl pr <id> "#42" --url https://github.com/org/repo/pull/42
     ```
   - Attach or update custom `key=value` metadata (queryable via `tl list --meta key=value`):
     ```bash
     tl meta set <id> component=parser env=dev
     tl meta ls <id>
     tl meta rm <id> env
     ```
   - Record your agent session run (auto-detects local hostname if `--machine` is omitted; supports `--summary` or `--summary-file`):
     ```bash
     tl session <id> --session-id <session-id> --summary "Implemented fix and verified all tests pass"
     ```

4. **Track discovered work & dependencies**
   - File bugs, follow-ups, or subtasks instead of leaving TODOs untracked:
     ```bash
     tl create "Handle empty input in tokenizer" -t bug -p 1 --parent <id> --tag parser --meta component=parser
     ```
   - Record blocking dependencies (cycle-checked):
     ```bash
     tl link <id> --blocked-by <blocker-id>
     ```
   - Issue types: `task` (default), `bug`, `feature`, `epic`, `chore`, `docs`, `question`, or any custom type.
   - Priorities: `0` (Critical) through `5` (Backlog), default `2`.

5. **Query & filter issues**
   ```bash
   tl list --meta component=parser --meta env=dev
   tl list --pr "#42"
   tl list --session <session-id> --machine <hostname>
   ```

6. **Finish cleanly**
   - Move to `review` if human review/PR approval is required, or mark `done` when complete and verified:
     ```bash
     tl state <id> review
     # or
     tl done <id>
     ```

### Rules
- Always claim an issue before starting implementation; never leave an abandoned issue stuck in `processing`.
- Always link commits (`tl commit <id>`), attach any PR (`tl pr <id> ...`), and record a session summary (`tl session <id> ...`) before marking an issue `review` or `done`.
- Check `tl list --mine` at the start of a session to resume any in-progress work before claiming new issues.
"##;
