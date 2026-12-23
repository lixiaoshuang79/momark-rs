<div align="center">

<img src=".github/assets/cover-en.webp" alt="MoMark. Writing at the core. Tools as plugins. A native Markdown editor for macOS, built in Rust." width="100%" />

[简体中文](README.md) · **English**

**macOS · Apple silicon · Alpha**　[DMG](https://github.com/lixiaoshuang79/momark-rs/releases/download/v2.0.0-alpha.4/MoMark-2.0.0-alpha.4-arm64.dmg) · [ZIP](https://github.com/lixiaoshuang79/momark-rs/releases/download/v2.0.0-alpha.4/MoMark-2.0.0-alpha.4-arm64.zip) · [Release notes](https://github.com/lixiaoshuang79/momark-rs/releases/tag/v2.0.0-alpha.4) · [Stable edition](https://github.com/lixiaoshuang79/momark/releases/latest) · [Plugin guide](docs/plugin-development.md)

</div>

MoMark is a Markdown editor for macOS designed for writing in Chinese. Open a folder and work directly in your `.md` files. When a sentence needs checking, leave a question on the passage, open the source beside it and return to the note when you revise.

The native edition uses **Rust** to parse, lay out and draw Markdown. On the same Mac, the app shrank from **389.3 MiB to 15.6 MiB**. Median time to a visible window fell from **1.10 seconds to 0.43 seconds**.

![An outline, a library lending policy and three numbered notes linked to passages in the draft.](.github/assets/writing-review.webp)

## What changed with Rust?

The editor draws text, tables and selections directly. Removing the bundled Chromium runtime accounts for much of the difference in size. Plugins use the system WKWebView when you open a website or run an embedded prototype.

| Apple M4 Mac | Electron | Native Rust | Reduction |
| :--- | ---: | ---: | ---: |
| App bundle | 389.3 MiB | **15.6 MiB** | 96.0% |
| ZIP download | 153.3 MiB | **9.0 MiB** | 94.1% |
| Launch to visible window | 1,098 ms | **429 ms** | 60.9% |
| Process tree RSS five seconds later | 707.1 MiB | **125.1 MiB** | 82.3% |

Both builds opened the same 200 KB Chinese Markdown file. Times and memory figures are medians of five runs per build. A visible window can precede completed layout. Summing RSS can count shared pages more than once, particularly across multiple processes. [Method and raw results](docs/native-benchmark.md)

## Writing at the core, tools as plugins

An essay may need little more than an outline. A product spec might need a working prototype, a reference site and a round of review. MoMark keeps the cursor, selection, layout and file handling in the editor. You choose the tools around it.

All three built-in plugins start enabled. Switch them independently in **Settings → Plugins**.

<p align="center"><img src=".github/assets/writing-plugins.webp" width="720" alt="Independent switches for embedded HTML, the browser panel and annotations" /></p>

**Embedded HTML.** Paste the contents of this example into Markdown source after a blank line, without the code fences. Return to the formatted view and check the box to see the renewal rule change. The file stores the HTML itself.

```html
<div>
  <label><input id="booked" type="checkbox">Another reader has a hold</label>
  <p id="rule">One renewal allowed</p>
  <script>
    const box = document.querySelector('#booked');
    box.onchange = () => {
      document.querySelector('#rule').textContent = box.checked ? 'Return by the due date' : 'One renewal allowed';
    };
  </script>
</div>
```

**Browser panel.** Press `⌥⌘1` to look up a notice online. Fit the page to the right panel while keeping your place in the draft.

**Annotations.** Select a sentence, choose Annotate and press `⌘ Return` to save your comment. Quotes and notes stay on your device, separate from the Markdown you send to readers.

### Build your own tool

The [sample plugin](examples/plugin-template) adds a character count command and a renderer for `badge` blocks. Once you build, install and authorize the plugin, this block becomes a card with a title and subtitle:

````markdown
```badge
Corner Library | Closed Mondays · Holds extended by one day
```
````

The text remains readable in other editors. Start with the [renderer](examples/plugin-template/src/lib.rs) to design your own block. Third-party executable plugins run as WebAssembly and currently support commands and fenced block renderers. Review their permissions at installation.

[Plugin guide](docs/plugin-development.md) · [Rust SDK](crates/momark-plugin-sdk) · [Built-in manifests](crates/momark-app/src/plugins)

## Follow a question through a revision

The policy pictured above says a book can be renewed once. The first note asks: **What if another reader has placed a hold?**

Press `⌥⌘2` to open the staff handbook in the Document panel. It says reserved books must be returned on time. With both documents in view, add the exception to the policy.

![The lending policy on the left and the staff handbook on the right.](.github/assets/writing-doc.webp)

> **Revised:** You may renew once before the due date. If another reader has placed a hold, please return the book on time.

Press `⌥⌘3` to return to the notes. Copy the round of feedback, then compare the quoted text with the revision in History. To hand off a draft to a colleague or an AI assistant, copy outstanding notes together with the passages they refer to.

## Install and build

The native alpha targets Apple silicon Macs running macOS 13 or later. Back up important documents and annotations before testing. The native and Electron editions share annotation data.

Choose an available ZIP or DMG from [Releases](https://github.com/lixiaoshuang79/momark-rs/releases) and drag 墨记 into Applications. For an unnotarized build, verify its source before choosing **Open Anyway** in System Settings → Privacy & Security. The [stable edition](https://github.com/lixiaoshuang79/momark/releases/latest) remains available.

With Rust and Xcode Command Line Tools installed, run the editor from the repository root:

```bash
cargo run --release
```

Build `dist/墨记.app` and a ZIP archive:

```bash
bash scripts/bundle-mac.sh
```

[Release notes](CHANGELOG.md) · [Contributing](.github/CONTRIBUTING.md) · [Privacy](docs/privacy.md) · [AGPL-3.0-only](LICENSE) · [Third-party notices](NOTICE.md)
