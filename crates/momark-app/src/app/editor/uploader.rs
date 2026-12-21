//! 图床上传：把剪贴板图片字节写入临时文件，调用 PicGo-Core 或自定义脚本上传，返回网址。
//!
//! 仅通过 `Command::new` 直接拉起可执行文件并传参，绝不经过 Shell 解析（本地文件路径可能
//! 含引号、`$()`，作为 Shell 命令参数会被执行）。本模块只在非 wasm32 目标编译（见
//! `editor.rs` 的模块声明），web 版不提供图床上传。

use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use momark_config::ImageUploaderService;
use momark_editor::DocumentId;
use momark_i18n::t;

/// 上传等得太久就杀掉子进程，避免卡死后台任务池。
const UPLOAD_TIMEOUT: Duration = Duration::from_secs(120);

/// 一次图床上传的结果：发起上传时的文档 `doc_id`、插入时作替代文字的 `alt`，以及上传结果
/// （成功为网址，失败为已本地化的原因）。
#[derive(Debug)]
pub(crate) struct ImageUploadOutcome {
    pub(crate) doc_id: DocumentId,
    pub(crate) alt: String,
    pub(crate) result: Result<String, String>,
}

/// 把图片字节 `png` 写入私有临时目录后按 `service` 上传，返回远端网址；上传完成后无论
/// 成败都删除临时目录。
pub(crate) fn upload_image_bytes(
    png: &[u8],
    service: ImageUploaderService,
    cli_script: Option<&str>,
) -> Result<String, String> {
    let (path, dir) = write_png_to_tmp(png).map_err(|e| e.to_string())?;
    let result = match service {
        ImageUploaderService::Picgo => upload_via_picgo(&path),
        ImageUploaderService::CliScript => {
            match cli_script.map(str::trim).filter(|s| !s.is_empty()) {
                Some(script) => upload_via_cli(script, &path),
                None => Err(t!("editor-paste-image-upload-no-script").to_owned()),
            }
        }
    };
    let _ = momark_backend::fs::remove_all(&dir);
    result
}

/// 把 `png` 写入系统临时目录下新建的私有子目录，文件名为内容指纹加 `.png`；返回文件路径与
/// 其所在目录（调用方上传完成后删除整个目录）。
///
/// 文件名按内容而非固定名字：一些上传器（如 `PicGo` 的 `[path]` 转换器）按本地文件名的 basename
/// 取远端 key，固定名字会让每次粘贴的图片都覆盖同一远端地址，编辑器按网址缓存后全都显示成
/// 第一张图。子目录本身每次调用都重新生成，避免并发上传相同内容时互相覆盖临时文件。
fn write_png_to_tmp(png: &[u8]) -> std::io::Result<(PathBuf, PathBuf)> {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("momark-upload-{}-{seq}", std::process::id()));
    momark_backend::fs::create_dir_all(&dir)?;
    #[cfg(unix)]
    let _ = momark_backend::fs::set_mode(&dir, 0o700);
    let path = dir.join(format!("{}.png", content_fingerprint(png)));
    momark_backend::fs::write(&path, png)?;
    Ok((path, dir))
}

/// `bytes` 内容的指纹（FNV-1a 64 位，十六进制），只用于临时文件命名；不追求密码学强度，
/// 只要求不同内容大概率得到不同名字。
fn content_fingerprint(bytes: &[u8]) -> String {
    const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0000_0100_0000_01b3;
    let mut hash = OFFSET;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(PRIME);
    }
    format!("{hash:016x}")
}

/// 调用本机 PicGo-Core（`picgo u <path>`）上传 `path`，解析其标准输出中的网址；图床本身的
/// 目标由用户自行在 `PicGo` 侧配置（`picgo set uploader`）。
fn upload_via_picgo(path: &Path) -> Result<String, String> {
    let mut cmd = Command::new(if cfg!(windows) { "picgo.exe" } else { "picgo" });
    cmd.arg("u").arg(path);
    apply_preferred_path(&mut cmd);
    match run_capture(cmd) {
        Ok((stdout, stderr)) => parse_picgo_output(&format!("{stdout}\n{stderr}")).ok_or_else(|| {
            t!(
                "editor-paste-image-upload-parse-failed",
                output = truncate(&stdout, 400)
            )
        }),
        Err(RunError::NotFound) => Err(t!("editor-paste-image-upload-picgo-missing").to_owned()),
        Err(RunError::Failed(message)) => Err(message),
    }
}

/// 调用设置中配置的自定义脚本 `script <path>`，把标准输出（去首尾空白）当作网址。
fn upload_via_cli(script: &str, path: &Path) -> Result<String, String> {
    let mut cmd = Command::new(script);
    cmd.arg(path);
    apply_preferred_path(&mut cmd);
    match run_capture(cmd) {
        Ok((stdout, _stderr)) => {
            let url = stdout.trim();
            if url.is_empty() {
                Err(t!("editor-paste-image-upload-cli-empty").to_owned())
            } else {
                Ok(url.to_owned())
            }
        }
        Err(RunError::NotFound) => Err(t!(
            "editor-paste-image-upload-cli-missing",
            path = script
        )),
        Err(RunError::Failed(message)) => Err(message),
    }
}

/// 为上传子进程追加常见安装目录到 `PATH`：图形界面启动的进程有时拿不到终端里配置过的
/// `PATH`（macOS Homebrew、各种全局 npm 前缀）。
fn apply_preferred_path(cmd: &mut Command) {
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    let extra: &[&str] = if cfg!(target_os = "macos") {
        &["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin", "/bin"]
    } else if cfg!(target_os = "linux") {
        &["/usr/local/bin", "/usr/bin", "/bin"]
    } else {
        &[]
    };
    for dir in extra {
        let dir = PathBuf::from(dir);
        if !dirs.contains(&dir) {
            dirs.push(dir);
        }
    }
    if let Some(home) = std::env::var_os("HOME") {
        for suffix in [".npm-global/bin", ".npm/bin", ".local/bin"] {
            let dir = PathBuf::from(&home).join(suffix);
            if !dirs.contains(&dir) {
                dirs.push(dir);
            }
        }
    }
    if let Ok(joined) = std::env::join_paths(&dirs) {
        cmd.env("PATH", joined);
    }
}

/// [`run_capture`] 的失败原因：可执行文件未找到（提示安装/配置路径），或已启动但失败
/// （已带上可展示给用户的原因）。
enum RunError {
    NotFound,
    Failed(String),
}

/// 启动 `cmd` 并等待退出，返回标准输出与标准错误（成功时）；超时杀掉子进程。
///
/// 启动后立即在后台线程排空 stdout/stderr 再进入等待循环，避免子进程输出撑满管道缓冲区
/// 后被我们的忙等阻塞（见 `export/pandoc.rs` 同样的处理）。
fn run_capture(mut cmd: Command) -> Result<(String, String), RunError> {
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut cmd, 0x0800_0000);

    let mut child = match cmd.spawn() {
        Ok(child) => child,
        Err(error) if error.kind() == ErrorKind::NotFound => return Err(RunError::NotFound),
        Err(error) => return Err(RunError::Failed(error.to_string())),
    };

    let stdout_reader = child.stdout.take().map(|mut out| {
        thread::spawn(move || {
            let mut buf = String::new();
            let _ = out.read_to_string(&mut buf);
            buf
        })
    });
    let stderr_reader = child.stderr.take().map(|mut err| {
        thread::spawn(move || {
            let mut buf = String::new();
            let _ = err.read_to_string(&mut buf);
            buf
        })
    });

    let deadline = Instant::now() + UPLOAD_TIMEOUT;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let stdout = stdout_reader
                    .and_then(|h| h.join().ok())
                    .unwrap_or_default();
                let stderr = stderr_reader
                    .and_then(|h| h.join().ok())
                    .unwrap_or_default();
                if status.success() {
                    return Ok((stdout, stderr));
                }
                let detail = if stderr.trim().is_empty() {
                    stdout.trim()
                } else {
                    stderr.trim()
                };
                let message = if detail.is_empty() {
                    status.to_string()
                } else {
                    detail.to_owned()
                };
                return Err(RunError::Failed(message));
            }
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(RunError::Failed(
                        t!("editor-paste-image-upload-timeout").to_owned(),
                    ));
                }
                thread::sleep(Duration::from_millis(20));
            }
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(RunError::Failed(error.to_string()));
            }
        }
    }
}

/// 从 PicGo-Core 的标准输出（可能混有标准错误）中解析出上传成功的网址。
///
/// 依次尝试：按行找 JSON 对象/数组，`success` 为真时取 `imgUrl`/`url`/`result` 数组末项；
/// 形如 `success: https://…` 的单行；`[PicGo SUCCESS]:` 标记后的网址。
fn parse_picgo_output(text: &str) -> Option<String> {
    let cleaned = strip_ansi(text);
    for line in cleaned.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let looks_like_json = (line.starts_with('{') && line.ends_with('}'))
            || (line.starts_with('[') && line.ends_with(']'));
        if looks_like_json
            && let Ok(value) = serde_json::from_str::<serde_json::Value>(line)
            && let Some(url) = picgo_json_url(&value)
        {
            return Some(url);
        }
        if let Some(url) = picgo_kv_url(line) {
            return Some(url);
        }
    }
    let (_, candidate) = cleaned.rsplit_once("[PicGo SUCCESS]:")?;
    let candidate = candidate.trim();
    (candidate.starts_with("http://") || candidate.starts_with("https://"))
        .then(|| candidate.to_owned())
}

/// 去掉文本里的 ANSI 颜色控制码（`ESC [ … m`），`PicGo` 的终端输出常带着它们。
fn strip_ansi(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' && chars.peek() == Some(&'[') {
            chars.next();
            for next in chars.by_ref() {
                if next == 'm' {
                    break;
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// 一行解析出的 JSON 值 `success` 为真时，取其中的网址（`imgUrl`/`url`，或 `result`
/// 数组的最后一项）。
fn picgo_json_url(value: &serde_json::Value) -> Option<String> {
    if value.get("success").and_then(serde_json::Value::as_bool) != Some(true) {
        return None;
    }
    if let Some(url) = value.get("imgUrl").and_then(serde_json::Value::as_str) {
        return Some(url.to_owned());
    }
    if let Some(url) = value.get("url").and_then(serde_json::Value::as_str) {
        return Some(url.to_owned());
    }
    value
        .get("result")
        .and_then(serde_json::Value::as_array)
        .and_then(|arr| arr.last())
        .and_then(serde_json::Value::as_str)
        .map(str::to_owned)
}

/// 匹配形如 `success: https://…`（或 `succeeded`/`uploaded`，大小写不敏感）的单行输出，
/// 取关键字之后的首个网址。
fn picgo_kv_url(line: &str) -> Option<String> {
    let lower = line.to_ascii_lowercase();
    for key in ["success", "succeeded", "uploaded"] {
        let Some(pos) = lower.find(key) else {
            continue;
        };
        let rest = &line[pos + key.len()..];
        let rest = rest.trim_start_matches(|c: char| c.is_whitespace() || c == ':');
        if let Some(url) = rest.split_whitespace().next()
            && (url.starts_with("http://") || url.starts_with("https://"))
        {
            return Some(url.to_owned());
        }
    }
    None
}

/// 截断 `text` 到最多 `max` 个字符，超出时补 `…`；用于把命令输出塞进错误提示。
fn truncate(text: &str, max: usize) -> String {
    let text = text.trim();
    if text.chars().count() <= max {
        text.to_owned()
    } else {
        let short: String = text.chars().take(max).collect();
        format!("{short}…")
    }
}
