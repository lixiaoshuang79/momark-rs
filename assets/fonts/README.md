# 墨记主题内置字体

与墨记 1.x（`renderer/assets/fonts`）同一批字体，由 `scripts/fonts.sh` 从 woff2 转为 ttf，打包时放进
`墨记.app/Contents/Resources/fonts`。

| 文件 | 用途 | 来源与许可 |
|---|---|---|
| `Geist.ttf` | 正文与界面拉丁字母的开源替代（无衬线） | Geist，SIL Open Font License 1.1 |
| `Newsreader.ttf` | 一级标题的开源替代（衬线） | Newsreader，SIL Open Font License 1.1 |
| `Anthropic.ttf`、`AnthropicSerif.ttf` | 正文与一级标题（同 1.x 的 `--font-body` / `--font-display`） | 与 1.x 相同，不入库（`.gitignore`），打包时从 1.x 源目录转换 |

缺少 Anthropic 两款时字体栈依次落到系统里安装的同名字体、Geist / Newsreader，中文为苹方 / 宋体。
