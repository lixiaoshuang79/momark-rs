# NOTICE — merman 主题色

`crates/momark-typeset/src/diagram/presets.rs` 中的类别强调色移植自
[merman](https://github.com/Latias94/merman) `v0.14.0`
（commit `79b822aac72c607bf9679bc25b01c6142ce6eb99`）。

## 来源文件

上游 `crates/merman-theme-contract/assets/presets/` 目录：

| 预设 id | 源文件 | 取用字段 | 处理 |
|---|---|---|---|
| studio | `studio.theme.json` | `appearances.{light,dark}.data.ink` | 10 色中取原下标 0–4、7–9 共 8 色 |
| monograph | `monograph.theme.json` | 同上 | 6 色原样保留，另按原灰阶等差步长衍生 2 色 |
| prism | `prism.theme.json` | 同上 | 8 色原样照搬 |
| swiss | `swiss.theme.json` | 同上 | 8 色原样照搬 |
| tokyo | `tokyo.theme.json` | 同上 | 8 色原样照搬 |
| gruvbox | `gruvbox.theme.json` | 同上 | 8 色原样照搬 |
| high-contrast | `high-contrast.theme.json` | 同上 | 8 色原样照搬 |
| aurora | `aurora.theme.json` | 同上 | 8 色原样照搬 |

修改内容：仅抽取十六进制色值写入 Rust 常量数组，未改动上游源文件。

## 许可

merman 以 MIT License 授权，Copyright (c) 2026 merman contributors。

```
MIT License

Copyright (c) 2026 merman contributors

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```
