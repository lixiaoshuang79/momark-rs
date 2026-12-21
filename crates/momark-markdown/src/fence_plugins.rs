//! 墨记：插件提供的代码块渲染器（如 ```chart、```abc 乐谱）。
//!
//! 宿主（`momark-app`）在插件启用、授权后登记认领的语言和一个渲染函数；排版遇到这些语言的
//! 代码块时调用渲染函数取得 SVG 文件路径，按图片显示。渲染失败时退回普通代码块。

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Arc, RwLock};

/// 渲染函数：`(语言, 源码, 深色)` → 渲染结果（SVG 文件）的路径。
pub type Renderer = Arc<dyn Fn(&str, &str, bool) -> Option<PathBuf> + Send + Sync>;

#[derive(Default)]
struct Registry {
    langs: HashSet<String>,
    renderer: Option<Renderer>,
}

static REGISTRY: RwLock<Option<Registry>> = RwLock::new(None);

/// 登记认领的语言（小写）与渲染函数；`langs` 为空时清除。
pub fn set(langs: impl IntoIterator<Item = String>, renderer: Option<Renderer>) {
    let langs: HashSet<String> = langs.into_iter().map(|l| l.to_ascii_lowercase()).collect();
    if let Ok(mut r) = REGISTRY.write() {
        *r = (!langs.is_empty()).then(|| Registry { langs, renderer });
    }
}

/// 是否有插件认领 `lang`。
pub fn claims(lang: &str) -> bool {
    let lang = lang.to_ascii_lowercase();
    REGISTRY
        .read()
        .is_ok_and(|r| r.as_ref().is_some_and(|r| r.langs.contains(&lang)))
}

/// 用插件渲染一个代码块；没有插件认领或渲染失败时返回 `None`。
pub fn render(lang: &str, source: &str, dark: bool) -> Option<PathBuf> {
    let renderer = {
        let r = REGISTRY.read().ok()?;
        let r = r.as_ref()?;
        if !r.langs.contains(&lang.to_ascii_lowercase()) {
            return None;
        }
        r.renderer.clone()?
    };
    renderer(lang, source, dark)
}
