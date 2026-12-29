# Privacy and feedback

MoMark reads and writes local Markdown files. Annotations are stored separately on your device and contain quoted text and notes. Check both when sharing or backing up your work.

MoMark links its skill to installed local agents. Programs running as the same user can request the selection and annotations of an active, saved document by file path. An agent may send that content to its model provider depending on its settings. See [Agent controls](AGENT_INSTALL.md#privacy-and-controls) to opt out.

The macOS GitHub build checks for updates at startup and daily by default. It sends no document text or annotations with these requests. It downloads and verifies the package in the background, then installs and restarts when documents are saved and MoMark is inactive. Turn this off in Settings → General → Automatic Updates.

Opening a website in the side panel sends requests to that site. Remote resources in documents may also send requests. If you enable image uploads, pasted images go to the configured service. Check the destination before pasting sensitive material.

Use sample documents for [public reports](https://github.com/lixiaoshuang79/momark-rs/issues). Remove account details, paths, credentials and private content from screenshots and logs. Report vulnerabilities [privately](../.github/SECURITY.md).
