# Momark and local agents

## Setup

Launch the installed macOS app or Linux deb once after installing or updating. At normal release startup Momark links the bundled CLI and the packaged copy of [SKILL.md](../skills/momark/SKILL.md) through `~/.local/share/momark/agent/`. Restart the agent to refresh discovery.

Momark checks installed clients using the [global skill directories](https://github.com/vercel-labs/skills/blob/main/docs/agents.md). It creates a single shared entry for clients that read the same location.

| Client | Global entry |
| --- | --- |
| Codex, Cursor, GitHub Copilot, Gemini CLI, OpenCode, Windsurf, Cline, Kimi, Qwen Code, Kiro, Roo Code, Amp, Zed and other shared readers | `~/.agents/skills/momark` |
| Claude Code | `~/.claude/skills/momark` |
| [WorkBuddy](https://www.workbuddy.ai/docs/workbuddy/From-Beginner-to-Expert-Guide/Function-Description/Skills) | `~/.workbuddy/skills/momark` |
| [Qoder](https://docs.qoder.com/cli/Skills) and Qoder CN | `~/.qoder/skills/momark` and `~/.qoder-cn/skills/momark` |
| [QoderWork](https://docs.qoder.com/zh/qoderwork/skills) | `~/.qoderwork/skills/momark` |
| [千问办公 / QwenWork](https://docs.qwenwork.cn/features/skills) | `~/.qwenworkcn/skills/momark` |
| [豆包工作 / DoubaoWork](https://docs.volcengine.com/docs/agent-toolkit/force-skill-installation-guide?lang=zh) on macOS | `~/Library/Application Support/DoubaoWork/<profile>/.doubaowork/agent_mode/workspace/.user_skills/momark` |
| Doubao desktop work mode on macOS | `~/Library/Application Support/Doubao/<profile>/.doubao/agent_mode/workspace/.user_skills/momark` |
| Antigravity IDE | `~/.gemini/config/skills/momark` |
| OpenClaw, Hermes, Continue, Trae, Trae CN, CodeBuddy and other dedicated readers | `skills/momark` under the detected client directory |

Install the client and run it once so it creates its profile. Momark checks again on the next launch. A client must support global SKILL.md discovery and local command execution. Project-only and remote environments do not inherit local files.

### 国内办公客户端

先启动办公客户端并创建一次本地任务，再启动墨记，重新打开客户端并新建会话。千问办公和 Qwen Code 各用自己的入口。豆包工作仅在对应客户端有一个已初始化的用户技能目录时自动同步，内置技能目录不受影响。若同一客户端有多个账号目录，或客户端不识别软链接，请在目标账号的技能管理页手动导入 `momark-skill.zip`，也可以解压后选择包含 `SKILL.md` 的 `momark` 文件夹。手动导入的副本需要自行更新。

可以用一份已保存的测试文档验证。先说「生成一份 Markdown 周报，用墨记预览」，在墨记中选中一句并标注，再说「读出我刚选的句子和标注，先别改」。客户端需要能在本机执行 `~/.local/bin/momark-cli` 并有权读取该文件。仅能在云端运行的会话无法读取本机选区。

Existing files, directories and unrelated links at public destinations are left alone. A private link is updated only when its previous target matches its receipt. Check with `ls -ld ~/.local/bin/momark-cli ~/.claude/skills/momark ~/.agents/skills/momark`. If there is a conflict, report it and use the bundled executable directly. Never force links, change PATH, install hooks or replace the default Markdown handler automatically.

Debug builds, tests, AppImage and secondary `--new-instance` launches skip automatic setup. For source builds use `cargo build -p momark -p momark-cli` and run the binaries in `target/debug`. Windows packages include the CLI next to the app. Automatic linking and live context currently require Unix. Other agents can load the repository skill manually.

## Preview and edit

For ordinary writing, keep using the agent's own editor. After saving a finished document, request one preview from its workspace when a window is appropriate. Preview resolves the CLI's symlinks to find the bundled app. A failed preview does not undo a save. No workspace initialization, attribution hook or running Momark window is required to write Markdown.

```sh
momark-cli preview notes/draft.md
```

For an edit based on a selection or annotation, query the open document directly. Reopening it could disturb the selection. A committed `write --source ai` stores attribution and a baseline separately under `.momark/`. Preview and dry runs do not create those records.

```sh
momark-cli context notes/draft.md --json
momark-cli read notes/draft.md --json
momark-cli write notes/draft.md --from revised.md --expect-rev "$REV" --expect-context "$TOKEN" --source ai --dry-run --json
```

Use the returned `rev` and `context` for REV and TOKEN. Require the read revision to match. Remove `--dry-run` only for a requested edit after inspecting the diff. Context changes, including a selection-only change, require a fresh review. Exit 4 signals a conflict. The checks are optimistic and do not lock the GUI against concurrent typing.

## Privacy and controls

The local single-instance socket answers read-only queries from same-user processes for an explicit canonical path. No clipboard, persistent selection file or network service is involved. The file must be saved, unique across the primary instance's windows and active in its window. Multicursor selections are rejected. Source ranges are zero-based, half-open Unicode character offsets in the editor buffer. Rendered selections return text only. Only current unarchived notes are included. A disabled annotation plugin returns null.

Set `{"experimental":{"agent":false}}` in user configuration and restart to opt out. This stops automatic synchronization, CLI preview requests and live access. Existing links remain, as do standalone CLI file operations. The experimental attribution UI and optional attribution hooks are independent. To configure hooks on request, see `momark-cli guide`.
