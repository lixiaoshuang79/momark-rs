<div align="center">

<img src=".github/assets/cover.webp" alt="墨记 MoMark · 写作是内核，万物皆插件。为中文写作设计的原生 Markdown 编辑器" width="100%" />

**简体中文** · [English](README.en.md)

**macOS · Apple 芯片 · Alpha**　[DMG](https://github.com/lixiaoshuang79/momark-rs/releases/download/v2.0.0-alpha.1/MoMark-2.0.0-alpha.1-arm64.dmg) · [ZIP](https://github.com/lixiaoshuang79/momark-rs/releases/download/v2.0.0-alpha.1/MoMark-2.0.0-alpha.1-arm64.zip) · [发布说明](https://github.com/lixiaoshuang79/momark-rs/releases/tag/v2.0.0-alpha.1)　·　[下载稳定版](https://github.com/lixiaoshuang79/momark/releases/latest)　·　[插件开发指南](docs/plugin-development.md)

</div>

墨记是 macOS 上的中文 Markdown 编辑器。打开一个文件夹，就能在原来的 `.md` 文件里写作。写到需要查证的地方，选中一句话留下问题，把参考资料放到右边。改完稿，再沿着这些标注逐条核对。

这次重写，墨记把 Markdown 的解析、排版和绘制都交给了 **Rust**。在同一台 Mac 上，应用从 **389.3 MiB 缩到 15.6 MiB**，启动到窗口出现的中位时间从 **1.10 秒降到 0.43 秒**。

![墨记写作窗口。左侧是常驻大纲，正文中三处标注与右栏的三条修改意见一一对应。](.github/assets/writing-review.webp)

## 换成 Rust，省下了什么？

编辑区直接绘制文字、表格和选区。应用包省去了整套 Chromium 运行时。需要打开网页或运行内嵌原型时，相关插件再调用 macOS 自带的 WKWebView。

| 同一台 Apple M4 Mac | Electron 版 | Rust 原生版 | 减少 |
| :--- | ---: | ---: | ---: |
| 应用体积 | 389.3 MiB | **15.6 MiB** | 96.0% |
| ZIP 下载体积 | 153.3 MiB | **9.0 MiB** | 94.1% |
| 启动至主窗口出现 | 1,098 ms | **429 ms** | 60.9% |
| 窗口出现 5 秒后，进程树 RSS 合计 | 707.1 MiB | **125.1 MiB** | 82.3% |

两版交替打开同一份约 200 KB 的中文 Markdown，各测五次取中位数。窗口出现时，长文可能仍在排版。RSS 相加会重复计算共享内存，尤其影响多进程应用。详见[测试方法与逐轮数据](docs/native-benchmark.md)。

## 万物皆插件

写一篇随笔，可能只用到正文和大纲。评审一份产品方案，同一篇文稿里还要放交互原型，旁边要查资料，改动前后要能对照。墨记把这些需求拆成可以分别开关的工具，把光标、选区、排版和文件保存留在编辑器内核。

在 **设置 → 插件** 中，随应用安装的三个插件默认开启，可以单独关闭。

<p align="center"><img src=".github/assets/writing-plugins.webp" width="720" alt="插件设置：内嵌 HTML、浏览器面板、标注，各有独立开关" /></p>

**内嵌 HTML**　把交互示例写进文稿。试着把下面这段直接粘到 Markdown 源码的空行后，保留首尾标签。切回排版视图，勾选「已有其他读者预约」，观察续借条件如何变化。保存到文件里的仍是这几行 HTML。

```html
<div>
  <label><input id="booked" type="checkbox">已有其他读者预约</label>
  <p id="rule">可续借一次</p>
  <script>
    const box = document.querySelector('#booked');
    box.onchange = () => {
      document.querySelector('#rule').textContent = box.checked ? '请按期归还' : '可续借一次';
    };
  </script>
</div>
```

**浏览器面板**　按 `⌥⌘1` 在右栏打开网页。核对在线公告时，可以将页面设为「适应宽度」，左边的稿子保留在当前段落。

**标注**　选中原句，点击「标注」，写下修改意见，按 `⌘ Return` 保存。引文和备注单独保存在本机，发给读者的 `.md` 里只有正文。

### 还可以自己加什么？

随仓库提供的[示例插件](examples/plugin-template)给命令面板加了字数统计，也教会了编辑器识别一种叫 `badge` 的代码块。编译、安装并授权这个插件后，下面两段文字会排成一张带标题和副标题的卡片：

````markdown
```badge
街角图书馆 | 周一闭馆，预约保留期顺延
```
````

换到其他编辑器，标题和说明仍然可读。想给自己的文稿添加专用的代码块，可以从[渲染函数](examples/plugin-template/src/lib.rs)改起。第三方可执行插件以 WebAssembly 运行，目前支持命令与围栏代码块渲染。安装时可查看申请的权限。

[开发指南](docs/plugin-development.md) · [Rust SDK](crates/momark-plugin-sdk) · [三个内置插件的清单](crates/momark-app/src/plugins)

## 从一条标注到一次改稿

首页截图里，《借阅规则》写着「到期前可续借一次」。第一条标注问：**有人预约的书还能续借吗？**

按 `⌥⌘2`，从右栏「文档」打开《馆员手册》。手册里有一句「有其他读者预约的馆藏，到期后须归还」。两份文稿并排，就能把例外补回原文。

![左边的借阅规则保留三处标注，右边的馆员手册列出续借条件与闭馆日的处理办法。](.github/assets/writing-doc.webp)

> **修订后**　到期前可续借一次。若已有其他读者预约，请按期归还。

按 `⌥⌘3` 回到标注面板。复制本轮标注后，在「历史」中对照「标注时」与「现在」，检查例外是否写清楚。需要交给同事或 AI 改稿时，可以一次复制尚未复制的标注，连同原句一起交付。

## 安装与构建

原生版处于 **Alpha** 阶段，适用于搭载 Apple 芯片、运行 macOS 13 或更高版本的 Mac。测试前请备份重要文稿和标注；原生版与 Electron 版共用标注数据。

从**macOS · Apple 芯片 · Alpha**　[DMG](https://github.com/lixiaoshuang79/momark-rs/releases/download/v2.0.0-alpha.1/MoMark-2.0.0-alpha.1-arm64.dmg) · [ZIP](https://github.com/lixiaoshuang79/momark-rs/releases/download/v2.0.0-alpha.1/MoMark-2.0.0-alpha.1-arm64.zip) · [发布说明](https://github.com/lixiaoshuang79/momark-rs/releases/tag/v2.0.0-alpha.1)选择可用的 ZIP 或 DMG，将「墨记」拖入「应用程序」。首次打开未公证的构建时，请核实下载来源，再到「系统设置 → 隐私与安全性」选择「仍要打开」。日常写作可继续使用[稳定版](https://github.com/lixiaoshuang79/momark/releases/latest)。

安装 Rust 和 Xcode 命令行工具后，在仓库根目录启动编辑器：

```bash
cargo run --release
```

构建 `dist/墨记.app` 和 ZIP：

```bash
bash scripts/bundle-mac.sh
```

[更新记录](CHANGELOG.zh-CN.md) · [参与开发](.github/CONTRIBUTING.md) · [隐私与反馈](docs/privacy.zh-CN.md) · [AGPL-3.0-only](LICENSE) · [第三方许可与署名](NOTICE.md)
