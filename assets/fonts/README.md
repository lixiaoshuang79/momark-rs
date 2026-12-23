# 墨记主题内置字体

公开构建在 `墨记.app/Contents/Resources/fonts` 中附带 Geist、Newsreader 和两份 OFL 许可。`scripts/fonts.sh` 可供本地开发时转换字体。

| 文件 | 用途 | 来源与许可 |
|---|---|---|
| `Geist.ttf` | 正文与界面拉丁字母的开源替代（无衬线） | Geist，SIL Open Font License 1.1 |
| `Newsreader.ttf` | 一级标题的开源替代（衬线） | Newsreader，SIL Open Font License 1.1 |
| `Anthropic.ttf`、`AnthropicSerif.ttf` | 正文与一级标题（同 1.x 的 `--font-body` / `--font-display`） | 与 1.x 相同，不入库（`.gitignore`），仅供本机使用 |

缺少 Anthropic 两款时字体栈依次落到系统里安装的同名字体、Geist / Newsreader，中文为苹方 / 宋体。
