//! macOS 原生版的内置更新检查：Sparkle 未启用时，直接查询 GitHub Releases，取其中最新的
//! 已发布版本与当前版本比较（预发布与正式发布同等对待，alpha 就是主推版本），结果在设置的
//! 「通用 → 软件更新」与状态栏提示。手动检查只提示，自动检查另行验证并暂存官方安装包。
//!
//! 启动后 [`FIRST_CHECK`] 秒做第一次检查，之后每 [`CHECK_INTERVAL`] 秒一次；是否自动检查由
//! `update_auto_check` 决定（定时事件 `UpdateTick` 在事件循环里过滤）。检查在后台线程里用系统
//! `curl` 发出，跟随系统代理，结果通过窗口代理送回主线程更新各窗口共用的 `UpdateState`。

mod install;
pub(crate) use install::{discard, enable, try_restart};

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use crate::app::UserEvent;
use crate::momark::{UpdateState, WindowProxy};
use crate::web::Failure;

/// 发布所在的 GitHub 仓库。
const REPOSITORY: &str = "lixiaoshuang79/momark-rs";
/// 启动后第一次检查前等待的时间（秒）：留出打开窗口、恢复标签的时间。
const FIRST_CHECK: Duration = Duration::from_secs(5);
/// 两次检查之间的间隔（秒）：一天。
const CHECK_INTERVAL: Duration = Duration::from_secs(86_400);
/// 请求发布列表的最长等待时间（秒）。
const TIMEOUT: &str = "15";
/// 每次取回的发布条数；当前发布很少，取 30 条足够覆盖未来若干版本。
const PER_PAGE: usize = 30;

static PROXY: Mutex<Option<WindowProxy>> = Mutex::new(None);
static STARTED: AtomicBool = AtomicBool::new(false);
static BUSY: AtomicBool = AtomicBool::new(false);

/// 启动内置更新检查，返回是否启动（已经启动过时返回 `true`）。
///
/// 第一次检查由后台线程在 [`FIRST_CHECK`] 之后发出定时事件，与 Sparkle 的定时检查走同一条
/// 路径（受「自动检查更新」开关控制）；手动检查由设置页或「帮助 → 检查更新」触发。
pub(crate) fn start(proxy: WindowProxy) -> bool {
    if STARTED.swap(true, Ordering::SeqCst) {
        return true;
    }
    *PROXY.lock().unwrap_or_else(PoisonError::into_inner) = Some(proxy.clone());
    let _ = proxy.send_event(UserEvent::UpdateState(UpdateState::Idle));
    std::thread::spawn(move || {
        std::thread::sleep(FIRST_CHECK);
        loop {
            let _ = proxy.send_event(UserEvent::UpdateTick);
            std::thread::sleep(CHECK_INTERVAL);
        }
    });
    true
}

/// 检查更新。`user` 为真时是用户要求的（设置页按钮或菜单），结果会以提示条告知。
pub(crate) fn check(user: bool) {
    if !STARTED.load(Ordering::SeqCst) || BUSY.swap(true, Ordering::SeqCst) {
        return;
    }
    let Some(proxy) = PROXY.lock().unwrap_or_else(PoisonError::into_inner).clone() else {
        BUSY.store(false, Ordering::SeqCst);
        return;
    };
    let _ = proxy.send_event(UserEvent::UpdateState(UpdateState::Checking));
    std::thread::spawn(move || {
        let result = fetch_latest(momark_version::VERSION, user);
        BUSY.store(false, Ordering::SeqCst);
        let state = match result {
            Ok(Some(version)) => {
                let _ = proxy.send_event(UserEvent::UpdateFound(Some(version.clone())));
                UpdateState::Found(version)
            }
            Ok(None) => {
                let _ = proxy.send_event(UserEvent::UpdateFound(None));
                UpdateState::Latest
            }
            // 找到过新版本后再次检查失败：保留状态栏的更新按钮（见 `update_button`）。
            Err(failure) => UpdateState::Failed(Some(failure)),
        };
        let _ = proxy.send_event(UserEvent::UpdateState(state.clone()));
        if user {
            let _ = proxy.send_event(UserEvent::UpdateNotice(state));
        }
    });
}

/// 请求 GitHub Releases 并比较出版本：有新版本时返回它的版本号，没有时返回 `None`。
fn fetch_latest(current: &str, user: bool) -> Result<Option<String>, Failure> {
    let url = format!("https://api.github.com/repos/{REPOSITORY}/releases?per_page={PER_PAGE}");
    let output = install::curl()
        .args([
            "-fsS",
            "--max-filesize",
            "8388608",
            "--write-out",
            "%{http_code}",
            "--max-time",
            TIMEOUT,
            "-H",
            "Accept: application/vnd.github+json",
            "-H",
            "User-Agent: MoMark",
            "--",
            &url,
        ])
        .output()
        .map_err(|e| Failure::Other(e.to_string()))?;
    if !output.status.success() {
        return Err(curl_failure(
            output.status.code(),
            &String::from_utf8_lossy(&output.stderr),
        ));
    }
    let bytes = output.stdout.strip_suffix(b"200").ok_or(Failure::Server)?;
    let text = std::str::from_utf8(bytes).map_err(|_| Failure::Server)?;
    let newest = newest_from_api(text, current).map_err(Failure::Other)?;
    if !user && let Some(version) = &newest {
        install::prepare(text, version);
    }
    Ok(newest)
}

/// 从 GitHub Releases API 的 JSON 中挑出最新的已发布版本；比 `current` 新时返回它。
///
/// 草稿与不是 `v<语义化版本>` 格式的标签忽略；预发布与正式发布一并比较，按语义化版本取最大。
fn newest_from_api(json: &str, current: &str) -> Result<Option<String>, String> {
    let releases: serde_json::Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let items = releases
        .as_array()
        .ok_or_else(|| "发布列表的格式不对".to_owned())?;
    let mut newest: Option<&str> = None;
    for item in items {
        if item.get("draft").and_then(serde_json::Value::as_bool) == Some(true) {
            continue;
        }
        let Some(tag) = item.get("tag_name").and_then(serde_json::Value::as_str) else {
            continue;
        };
        let Some(version) = tag.strip_prefix('v') else {
            continue;
        };
        if !is_semver(version) {
            continue;
        }
        if newest.is_none_or(|best| momark_config::compare_versions(version, best).is_gt()) {
            newest = Some(version);
        }
    }
    Ok(newest
        .filter(|version| momark_config::compare_versions(version, current).is_gt())
        .map(str::to_owned))
}

/// `version` 是否为 `主.次.修订` 加可选预发布后缀的语义化版本。
fn is_semver(version: &str) -> bool {
    let (core, suffix) = version.split_once('-').unwrap_or((version, ""));
    let number = |s: &str| s.parse::<u32>().is_ok_and(|v| v.to_string() == s);
    core.split('.').count() == 3
        && core.split('.').all(number)
        && (core == version
            || suffix == "Alpha"
            || suffix
                .split_once('.')
                .is_some_and(|(kind, n)| matches!(kind, "alpha" | "beta" | "rc") && number(n)))
}

/// 把 curl 的退出码和错误输出归到 [`Failure`]，让设置页能写出失败原因。
fn curl_failure(code: Option<i32>, stderr: &str) -> Failure {
    match code {
        Some(22) => Failure::Server,
        Some(28) => Failure::Timeout,
        Some(5 | 97) => Failure::Proxy,
        Some(6 | 7 | 52 | 55 | 56) => Failure::Network,
        Some(35 | 51 | 58 | 60 | 77 | 83 | 90 | 91) => Failure::Certificate,
        _ => {
            let line = stderr
                .lines()
                .rev()
                .find(|line| line.contains("curl:"))
                .map(str::trim)
                .unwrap_or("curl failed");
            Failure::Other(line.chars().take(120).collect())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"[
        {"tag_name":"v2.0.0-alpha.4","draft":false,"prerelease":true},
        {"tag_name":"v2.0.0-alpha.5","draft":false,"prerelease":true},
        {"tag_name":"v2.0.0","draft":true,"prerelease":false},
        {"tag_name":"v2.0.0-alpha.3","draft":false,"prerelease":true},
        {"tag_name":"latest","draft":false,"prerelease":false},
        {"tag_name":"v1.9.3","draft":false,"prerelease":false}
    ]"#;

    #[test]
    fn newest_published_release_wins() {
        // 草稿 v2.0.0 不算；已发布的最新版本是 alpha.5。
        assert_eq!(
            newest_from_api(SAMPLE, "2.0.0-alpha.4").unwrap(),
            Some("2.0.0-alpha.5".to_owned())
        );
        // 已经是当前最新版本。
        assert_eq!(newest_from_api(SAMPLE, "2.0.0-alpha.5").unwrap(), None);
    }

    #[test]
    fn stable_release_is_offered_to_prerelease_users() {
        let json = r#"[
            {"tag_name":"v2.0.0-alpha.5","draft":false,"prerelease":true},
            {"tag_name":"v2.0.0","draft":false,"prerelease":false}
        ]"#;
        assert_eq!(
            newest_from_api(json, "2.0.0-alpha.5").unwrap(),
            Some("2.0.0".to_owned())
        );
    }

    #[test]
    fn malformed_or_tagless_responses_are_handled() {
        assert!(newest_from_api("not json", "2.0.0-alpha.4").is_err());
        assert!(newest_from_api("{}", "2.0.0-alpha.4").is_err());
        assert_eq!(newest_from_api("[]", "2.0.0-alpha.4").unwrap(), None);
        assert_eq!(
            newest_from_api(r#"[{"tag_name":"nightly"}]"#, "1.0.0").unwrap(),
            None
        );
    }

    #[test]
    fn curl_failures_map_to_readable_reasons() {
        assert_eq!(curl_failure(Some(28), ""), Failure::Timeout);
        assert_eq!(curl_failure(Some(22), ""), Failure::Server);
        assert_eq!(curl_failure(Some(6), ""), Failure::Network);
        assert!(matches!(
            curl_failure(Some(3), "curl: (3) URL rejected"),
            Failure::Other(message) if message.contains("URL rejected")
        ));
    }
}
