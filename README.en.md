<p align="center"><img src="crates/momark-app/assets/icon.png" width="96" alt="MoMark’s handwritten M"></p>
<h1 align="center">MoMark</h1>
<p align="center">Keep sources and review notes beside your draft.</p>
<p align="center"><a href="README.md">简体中文</a> · <a href="https://github.com/lixiaoshuang79/momark-rs/releases">Native builds</a> · <a href="CHANGELOG.md">Release notes</a></p>

MoMark is a Markdown editor designed for writing in Chinese. Open a local folder and edit the `.md` files in place. The right panel holds a reference document, a web page or your notes on the draft.

![A selection in the library lending policy and its numbered annotation in the right panel](.github/assets/review.png)

## Review a passage

The lending policy above says a book can be renewed once. What if someone else has reserved it? Save the document, select the sentence, choose **Annotate** in the floating toolbar and press `⌘ Return` to save your question. The number beside the sentence matches the note in the right panel.

- **Gather feedback.** Copy outstanding annotations together from the current list. Use a global note for comments on the entire draft.
- **Check revisions.** Open the history to compare the quoted passage with its current wording. Filter the list to show only changed passages.
- **Share the draft.** MoMark stores annotations separately on your device. Send the `.md` file for a clean copy, or include the copied notes with it.

## Read alongside your draft

Open the previous policy in the **Document** tab on the right while you write on the left. To check a published announcement, switch to **Web** and enter the address. Use the overflow menu to fit a wide page to the panel.

To edit two drafts, drag a tab to the edge of the editor. Each pane has its own tabs and scroll position.

Press `⌘P` to search titles and text in the open folder or `⌘F` to search the current document. Use the outline to jump between sections. Adjust the text width as a percentage in settings, or switch to source view to check the Markdown behind a table.

## Install or build

The native alpha targets Apple silicon Macs running macOS 13 or later. The [stable edition](https://github.com/lixiaoshuang79/momark/releases/latest) is also available.

Choose an available package from [Releases](https://github.com/lixiaoshuang79/momark-rs/releases). Extract the ZIP or open the DMG, then drag 墨记 into Applications. For an unnotarized build, verify the source before choosing **Open Anyway** in System Settings → Privacy & Security.

With Rust and Xcode Command Line Tools installed, run the editor from the repository root.

```bash
cargo run --release
```

To build `dist/墨记.app`, run the packaging script.

```bash
bash scripts/bundle-mac.sh
```

The editor parses, lays out and draws Markdown in Rust. The web panel uses WKWebView on macOS.

[Contributing](.github/CONTRIBUTING.md) · [Privacy](docs/privacy.md) · [AGPL-3.0-only](LICENSE) · [Third-party notices](NOTICE.md)
