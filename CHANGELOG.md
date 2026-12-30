## 2.0.5 Alpha · 2026-12-29

### ✨ Feature

- Link the bundled skill to installed local agents and expose preview selections and annotations to the CLI.
- With automatic checks enabled, Momark for macOS downloads and verifies GitHub releases in the background, then installs and restarts when all windows can close safely.

### 🐛 Fixes

- `momark-cli preview` now resolves symlinks to find the bundled Momark app.
- `write` re-checks the document on disk before writing to avoid overwriting concurrent changes.
- The Agent Skill is slimmer: daily writing stays in the agent's own tools, and finished Markdown deliverables are previewed in Momark by default.
- Release DMG uses LZMA compression, reducing its size from 11.2 MB to 7.2 MB.

## 2.0.4 Alpha · 2026-12-29

### 🐛 Fixes

- Clicking inside annotation notes, quick-phrase fields, the address bar while editing, and the property source editor now places the caret at the clicked position, with drag selection support.

## 2.0.3 Alpha · 2026-12-28

### 🐛 Fixes

- Remove stray selection-colored bars at the start of table cells and inline code fragments in the editable preview.

## 2.0.2 Alpha · 2026-12-28

### ✨ Feature

- Mermaid now includes eight palettes with light and dark variants. Flowcharts use shape and group colors by default and adjust low-contrast node labels.
- Customize flowchart nodes and edges with `classDef`, `class`, `:::`, `style` and `linkStyle`. Set category colors for timelines and other charts with `themeVariables`.
- Native Rust rendering retains diagram search, full-screen zoom and expansion.

## 2.0.1 Alpha · 2026-12-28

### ✨ Feature

- Reworked `⌘F` search highlighting and navigation: the current match's line gets a full-width band, the keyword itself gets a stronger background with deeper bold text, editable preview scrolls the match into view below the search bar, and matches inside Mermaid diagrams are highlighted with the diagram centered.
- The View → Theme menu now lists all 8 built-in themes (MoMark Light, Day, Paper, Mist, Dark, Night, Slate, Ink); choosing one switches immediately and shows a checkmark.

### ⚡ Optimization

- All six built-in themes now use MoMark 1.x typography, UI tokens, font stack and interaction styling while keeping their own palettes; custom themes also default to MoMark styling. Removed the old Plinth theme branches, legacy slash commands and icons.

### 🐛 Fixed

- Fixed several annotation history layout issues: long diffs overflowing onto buttons, code or bold snippets wrapping with the wrong font width and spilling into the other column, misaligned side-by-side before/now panes, overlapping group headers and labels, and the misplaced "Only changed" funnel icon.

## 2.0.0-alpha.8 · 2026-12-28

### 🐛 Fixed

- Fixed clicking inside an annotation note's inline editor not placing the caret: clicks now position the caret, with drag selection and double-click word selection. The global note field and the note field for new annotations behave the same way.
- Fixed the selection toolbar not appearing for text selected in Markdown table cells: selections inside table cells now show the formatting and Annotate toolbar, and inline formatting applies normally.

## 2.0.0-alpha.7 · 2026-12-28

### 🐛 Fixed

- Fixed remote images occasionally staying blank: a pending image draw now wakes the app for a retry when it times out after 15 seconds, zero-size draw requests are ignored, and a draw result whose size differs from the request no longer leaves the draw state stuck.

## 2.0.0-alpha.6 · 2026-12-25

### 🐛 Fixed

- Fixed remote images occasionally staying as the "图片" placeholder and never loading: concurrent downloads of the same cached image now share a single request, failed downloads are retried once, and the download timeout has been raised from 20 to 30 seconds.

## 2.0.0-alpha.5 · 2026-12-24

### ✨ Feature

- Added update checks. The app queries GitHub Releases at launch and once a day and notifies you when a newer version is available. Results appear in Settings → General → Software Update, the status bar and Help → Check for Updates. Click Update in the status bar to open the release page.

### ⚡ Optimization

- The selection formatting toolbar now enters with a short scale-and-rise fade (180 ms, anchored to the edge nearest the selection), closer to native popovers.
- Clear Formatting is dimmed and inert when the selection has no formatting, with a tooltip explaining why.

## 2.0.0-alpha.4 · 2026-12-23

### 🐛 Fixed

- Fixed remote images (such as an HTML `<img>` pointing to a COS URL) staying blank after the document is reloaded from disk. Pending image draw requests are now cleared on reload, and a draw task that stops responding is retried automatically.
- Fixed the editor right-click menu item Text Width → Custom… doing nothing. It now opens Settings on the Appearance page with the text width field active.

## 2.0.0-alpha.3 · 2026-12-23

### 🐛 Fixed

- Fixed the square app icon in Launchpad and Finder on macOS 13–15. The packaged app now uses an icon derived from the frozen original with rounded corners, margins and a soft shadow, following the macOS icon template. Dock, Launchpad and Finder all show the rounded icon on these systems; macOS 26 and later keep their own treatment with no visible change.
- Made the right-panel divider easier to drag: a wider hit area extends into the panel, and in the Web tab the part over the web view no longer starts a text selection in the page.

## 2.0.0-alpha.2 · 2026-12-23

### 🐛 Fixed

- Fixed the square Dock icon on macOS 13–15, which do not mask full-bleed icons automatically. On these systems the app now uses a rounded version of the icon with margins and a soft shadow, following the macOS icon template; newer systems keep their own icon treatment.

## 2.0.0-alpha.1 · 2026-12-23

First public alpha of native MoMark for Apple silicon Macs.

### ✨ Feature

- Annotate selected text and copy notes in document order from the right panel.
- Compare quoted passages with the revised text and filter the history to show changes.
- Open a reference document or website alongside a draft and fit web pages to the panel width.
- Set the text width as a percentage in settings.
