# Installing Momark CLI & Skill for AI Agents

These instructions are for an AI coding agent (Claude Code, Codex, Cursor, or another assistant) when a user asks to connect or install the Momark skill and CLI. Follow the steps in order. Ask the user before modifying their shell profile.

Momark is a local-first Markdown writing workspace. Your notes stay standard `.md` files on disk, while the headless **`momark-cli`** tool reads and writes workspace documents safely (with `--expect-rev` optimistic locking, local write locks, `--dry-run` diffs, and `--json` output) and keeps `.momark/attribution/` sidecars synchronized. The `momark` skill (`skills/momark/`) teaches your agent how to use it.

---

## 1. Check or Install `momark-cli`

First check if `momark-cli` is already on `PATH`:

```sh
momark-cli --version
```

If it prints `momark-cli <version>`, proceed to Step 2. Otherwise:

- **macOS (Packaged App)**: Open Momark and go to **Settings › Agent Connector › CLI (`momark-cli`) › Install**, or link the bundled binary yourself (no administrator password needed):

  ```sh
  mkdir -p ~/.local/bin
  ln -sf /Applications/Momark.app/Contents/MacOS/momark-cli ~/.local/bin/momark-cli
  ```

  If `~/.local/bin` is not in `PATH`, ask the user before adding `export PATH="$HOME/.local/bin:$PATH"` to `~/.zprofile`, and invoke `~/.local/bin/momark-cli` in the meantime.
- **Windows**: `momark-cli.exe` sits beside `momark.exe` in the installation folder (or add it to user `PATH`).
- **Linux**: `momark-cli` sits beside the `momark` executable in the package's `bin/` directory. Symlink it to `~/.local/bin/momark-cli`.
- **From Source Checkout**:

  ```sh
  cargo build --release -p momark-cli
  mkdir -p ~/.local/bin
  ln -sf "$PWD/target/release/momark-cli" ~/.local/bin/momark-cli
  ```

---

## 2. Install the Momark Skill

The universal skill lives in `skills/momark/` (`SKILL.md`). Install it with the [skills](https://github.com/vercel-labs/skills) CLI (requires Node.js):

### Claude Code

```sh
npx skills add lixiaoshuang79/momark-rs -g -a claude-code -y
```

### Codex

```sh
npx skills add lixiaoshuang79/momark-rs -g -a codex -y
```

### Other Agents

```sh
npx skills add lixiaoshuang79/momark-rs -g -y
```

Without Node.js, copy `skills/momark/` directly into your agent's skills folder (e.g., `~/.claude/skills/momark/` or `~/.agents/skills/momark/`).

---

## 3. Optional: Auto-Track AI Edits via Agent Hooks

Even when your agent uses its built-in file editing tools (`Edit` / `Write`) instead of `momark-cli write`, you can keep `.momark/attribution/` accurate by wiring a `PostToolUse` (and optional `PreToolUse`) hook:

```sh
momark-cli attr hook --workspace <WORKSPACE_DIR> --harness claude --event post --json
```

Supported harnesses: `claude`, `codex`, `cursor`. Read `momark-cli guide` for exact `.claude/settings.json` / `.cursor/hooks.json` snippets.

---

## 4. Verify

```sh
momark-cli --version
momark-cli ls --workspace <WORKSPACE_DIR> --json
momark-cli guide
```
