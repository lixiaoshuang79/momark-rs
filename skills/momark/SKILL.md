---
name: momark
description: Read, outline, safely edit Markdown workspaces and track AI content attribution using `momark-cli` without polluting `.md` files. Use when working inside a Momark Markdown workspace or configuring Claude Code / Codex / Cursor attribution hooks.
---

# Momark CLI (`momark-cli`)

`momark-cli` lets AI agents and scripts inspect and edit local Markdown workspaces safely while storing AI attribution metadata in `.momark/attribution/` (keeping `.md` files 100% pure plain text).

## Check availability

```sh
momark-cli --version
```

## Core workspace commands

```sh
momark-cli init [--workspace DIR]
momark-cli ls [SUBDIR] [--json]
momark-cli outline FILE [--json]
momark-cli read FILE [--lines START-END] [--json]
momark-cli write FILE (--text STR | --stdin | --from PATH) [--expect-rev REV] [--dry-run] [--source human|ai|quote|mixed] [--agent NAME] [--model ID] [--json]
momark-cli guide
```

### Safe editing rules for agents

1. **Read before writing**: run `momark-cli outline FILE` or `momark-cli read FILE --json` first to capture the file's `rev`.
2. **Prevent concurrent overwrites**: pass `--expect-rev REV` on `write`; exit code `4` (`conflict`) means the file changed on disk since you read it — re-read and retry instead of overwriting blindly.
3. **Preview large edits**: pass `--dry-run` on `write` to inspect line hunks before touching disk.
4. **Never hand-edit `.momark/`**: let `momark-cli` manage `.momark/attribution/` and `.momark/cache/baselines/` under the machine-local write lock.

## Attribution commands

```sh
momark-cli attr status FILE [--json]
momark-cli attr mark FILE (--lines START-END | --chars START-END | --all) [--source ai|quote|mixed] [--agent NAME] [--model ID]
momark-cli attr record FILE [--before PATH] [--source ai|quote|mixed] [--agent NAME] [--model ID]
momark-cli attr clear FILE [--lines START-END | --chars START-END | --all]
```

## Automatic Agent Hooks (Claude Code / Codex / Cursor)

When an agent uses its built-in file editing tools directly on `.md` files, configure `PreToolUse` and `PostToolUse` hooks to automatically snapshot the pre-edit baseline and diff-attribute the changes:

### Claude Code (`.claude/settings.json` or `~/.claude/settings.json`)

```json
{
  "hooks": {
    "PreToolUse": [
      {
        "matcher": "Edit|Write",
        "hooks": [{ "type": "command", "command": "momark-cli attr hook --harness claude --event pre" }]
      }
    ],
    "PostToolUse": [
      {
        "matcher": "Edit|Write",
        "hooks": [{ "type": "command", "command": "momark-cli attr hook --harness claude --event post" }]
      }
    ]
  }
}
```

### OpenAI Codex (`$CODEX_HOME/hooks.json`) & Cursor (`.cursor/hooks.json`)

Use `momark-cli attr hook --harness codex --event pre|post` or `momark-cli attr hook --harness cursor --event pre|post` with the same `PreToolUse`/`PostToolUse` payload piped on `stdin`.

## Exit codes

- `0`: success
- `1`: I/O or internal error (`io`)
- `2`: usage or invalid argument (`usage` / `bad_args`)
- `3`: file or workspace not found (`not_found`)
- `4`: revision conflict (`conflict`, e.g. `--expect-rev` mismatch)
