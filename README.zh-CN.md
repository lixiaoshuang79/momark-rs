<p align="center"><img src="crates/momark-app/assets/icon.png" width="96" alt="墨记手写 M 标志"></p>
<h1 align="center">墨记 MoMark</h1>
<p align="center">在原文旁查资料、留批注、核对改稿。</p>
<p align="center"><a href="README.en.md">English</a> · <a href="https://github.com/lixiaoshuang79/momark-rs/releases">下载原生版</a> · <a href="CHANGELOG.zh-CN.md">更新记录</a></p>

墨记是一款面向中文写作的 Markdown 编辑器。打开本地文件夹就能开始写作，文稿仍保存在原来的 `.md` 文件里。右栏可以放参考资料，也可以逐条记录需要修改的地方。

![墨记原生版中，借阅规则里的「到期前可续借一次」与右栏第一条标注相对应](.github/assets/review.png)

## 在原文上标注

写到「到期前可续借一次」，还没确认有人预约时能否续借。先保存文稿，选中这句话，点浮动工具栏的「标注」。输入问题后按 `⌘ Return` 保存。正文旁会出现编号，右栏同一编号下保留原句和备注。

- **整理意见**　切到「当前」，用底部的复制按钮汇总尚未复制的标注。针对整篇文稿的意见可以写在「全局备注」里。
- **复核改稿**　切到「历史」，对照「标注时」和「现在」的文字。打开「只看有变化」可以集中检查改过的段落。
- **分享文稿**　标注单独保存在本机。只发送 `.md` 文件时，对方收到的是正文。需要一并交付修改意见时，可将复制的标注附在文稿后面。

## 把参考资料放在右栏

核对借阅期限时，按 `⌥⌘2` 切到右栏「文档」，打开之前的借阅规定。左边继续写新稿，右边保留旧稿。查线上公告时，按 `⌥⌘1` 切到「网页」输入网址。页面过宽时，在「⋯」菜单里选择「适应宽度」。

如果需要同时编辑两份文稿，将一个标签拖到编辑区边缘即可分屏。每个窗格都有独立的标签和滚动位置。

## 写作与排版

| 场景 | 用法 |
| --- | --- |
| 查找笔记 | 打开文件夹后按 `⌘P` 搜索标题和正文。只查当前文稿时按 `⌘F`。 |
| 调整行长 | 在设置里按百分比指定正文宽度，给两侧留出阅读空间。 |
| 浏览长文 | 从大纲跳到相应章节，沿标题轨查看当前位置。 |
| 校对表格 | 在排版视图检查表头和数据，按 `⌘/` 切到源码查看 Markdown 分隔符。 |

## 安装与构建

原生版处于 Alpha 阶段，面向 Apple 芯片 Mac，要求 macOS 13 或更高版本。日常写作也可使用[墨记稳定版](https://github.com/lixiaoshuang79/momark/releases/latest)。

从[发布页](https://github.com/lixiaoshuang79/momark-rs/releases)下载可用的安装包，解压 ZIP 或打开 DMG，将「墨记」拖入「应用程序」。首次打开未公证的构建时，请先核对下载来源，再到「系统设置 → 隐私与安全性」选择「仍要打开」。

在安装了 Rust 和 Xcode 命令行工具的 Mac 上，从仓库根目录运行以下命令启动编辑器。

```bash
cargo run --release
```

生成的应用位于 `dist/墨记.app`，打包命令如下。

```bash
bash scripts/bundle-mac.sh
```

编辑器使用 Rust 实现 Markdown 解析、排版和绘制。macOS 网页面板使用系统的 WKWebView。

[参与开发](.github/CONTRIBUTING.md) · [隐私与反馈](docs/privacy.zh-CN.md) · [AGPL-3.0-only](LICENSE) · [第三方许可与署名](NOTICE.md)
