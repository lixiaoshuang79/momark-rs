//! 墨记：原生网页视图宿主（macOS `WKWebView`）。
//!
//! 「内嵌 HTML」等插件申请 `webview` 权限后，由宿主在排版留出的位置上叠加系统网页视图：
//! - 每个嵌入块一个 WKWebView，放在一个裁剪容器里：容器取「块范围 ∩ 正文可见区」，
//!   网页视图按块范围摆放，滚出正文区的部分被裁掉；
//! - 隔离：`nonPersistentDataStore`（不落盘、块之间不共享）、`baseURL = nil`（不透明源，读不到本地文件）；
//! - 页面通过 `momarkHeight` 消息回报内容高度（只接受数字），宿主记下后唤醒主循环重新排版；
//! - 页内点击链接、`target=_blank` 与 `window.open` 不在块里跳转，交给系统浏览器打开；
//!   页内 `<iframe>` 自己的加载照常；
//! - 一帧里没画到的块隐藏；长时间不可见的块回收。
//!
//! 只在主线程调用。核心不依赖它：只有启用了申请 `webview` 权限的插件，才会走到这里。

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::ffi::{CStr, CString};
use std::ptr::{self, NonNull};
use std::sync::OnceLock;

use objc2::rc::{Allocated, Retained};
use objc2::runtime::{AnyClass, AnyObject, Bool, ClassBuilder, Sel};
use objc2::{class, msg_send, sel};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use winit::window::Window;

use crate::app::hits::EmbedAt;

#[link(name = "WebKit", kind = "framework")]
unsafe extern "C" {}

/// 网页视图回报的内容高度的上下限（与排版一致）。
const MIN_HEIGHT: f64 = 60.0;
const MAX_HEIGHT: f64 = 1200.0;
/// 连续这么多帧没画到的网页视图会被回收。
const RECYCLE_AFTER_FRAMES: u32 = 900;

/// 注入每个页面：内容高度变化时报告给宿主。
const REPORT_HEIGHT: &CStr = cr#"(function () {
  let last = 0, scheduled = false;
  function measure() {
    scheduled = false;
    const de = document.documentElement, b = document.body;
    let h = Math.ceil(de.getBoundingClientRect().height);
    if (b) h = Math.max(h, Math.ceil(b.getBoundingClientRect().bottom + parseFloat(getComputedStyle(b).marginBottom || 0)));
    if (Math.abs(h - last) > 1) { last = h; window.webkit.messageHandlers.momarkHeight.postMessage(h); }
  }
  function schedule() { if (!scheduled) { scheduled = true; requestAnimationFrame(measure); } }
  window.addEventListener("load", schedule);
  try { new ResizeObserver(schedule).observe(document.documentElement); } catch (e) {}
  schedule(); setTimeout(schedule, 300); setTimeout(schedule, 1200);
})();"#;

/// 页面默认样式：与正文对齐的字体，边距收紧。
const BASE_STYLE: &str = "<meta charset=\"utf-8\"><style>html,body{margin:0;padding:8px;font-family:-apple-system,'PingFang SC',sans-serif;background:transparent;}</style>";

struct Entry {
    container: Retained<AnyObject>,
    web: Retained<AnyObject>,
    controller: Retained<AnyObject>,
    /// 导航代理（WKWebView 只弱引用它，由这里持有）。
    _delegate: Retained<AnyObject>,
    /// 悬停外壳：右下角的缩放工具条、拖拽手柄，以及它们的回调对象。
    shell: Shell,
    /// 当前内容缩放（`pageZoom`）。
    zoom: f64,
    /// 本帧块的大小（宽, 高），拖拽缩放从它开始。
    size: (f32, f32),
    /// 鼠标是否在块上。
    hovered: bool,
    unseen: u32,
    shown: bool,
}

/// 同 1.x 的 `.mu-html-frame-toolbar` 与 `.mu-html-frame-resizer`。
struct Shell {
    toolbar: Retained<AnyObject>,
    percent: Retained<AnyObject>,
    resizer: Retained<AnyObject>,
    _target: Retained<AnyObject>,
    _tracking: Retained<AnyObject>,
}

/// 缩放范围与步长（同 1.x：50%–200%，每次 ×1.1）。
const ZOOM_MIN: f64 = 0.5;
const ZOOM_MAX: f64 = 2.0;
const ZOOM_STEP: f64 = 1.1;
/// 拖拽缩放的最小宽高（同 1.x）。
const DRAG_MIN: (f32, f32) = (240.0, 160.0);
/// 工具条尺寸与离块右下角的距离（同 1.x：`right: 20px; bottom: 6px`）。
const TOOLBAR: (f64, f64) = (100.0, 26.0);
const TOOLBAR_INSET: (f64, f64) = (20.0, 6.0);
/// 拖拽手柄的边长。
const GRIP: f64 = 16.0;

/// 用户改了缩放或尺寸，要写回文档里块前的尺寸注释。
pub(crate) struct MetaEdit {
    /// 嵌入块的键。
    pub key: u64,
    /// 新的尺寸注释；全空表示去掉注释（复位）。
    pub meta: momark_preview::markdown::embed::FrameMeta,
}

/// 拖拽缩放进行中：块的键、起点（窗口坐标）、起始宽高。
struct Drag {
    key: u64,
    start: CGPoint,
    size: (f32, f32),
}

impl Drop for Entry {
    fn drop(&mut self) {
        // SAFETY: 主线程；先摘掉消息处理器（打破 controller → handler 的引用环），再移出视图层级。
        unsafe {
            let _: () = msg_send![&*self.controller, removeScriptMessageHandlerForName: &*ns_string(c"momarkHeight")];
            let _: () = msg_send![&*self.web, stopLoading];
            let _: () = msg_send![&*self.container, removeFromSuperview];
        }
    }
}

thread_local! {
    static ENTRIES: RefCell<HashMap<u64, Entry>> = RefCell::new(HashMap::new());
    static EDITS: RefCell<Vec<MetaEdit>> = const { RefCell::new(Vec::new()) };
    static DRAG: RefCell<Option<Drag>> = const { RefCell::new(None) };
}

/// 取出待写回文档的尺寸注释修改（每帧由应用调用）。
pub(crate) fn take_edits() -> Vec<MetaEdit> {
    EDITS.with_borrow_mut(std::mem::take)
}

/// 块当前的尺寸注释。
fn current_meta(key: u64) -> momark_preview::markdown::embed::FrameMeta {
    momark_preview::markdown::embed::source(key)
        .and_then(|s| momark_preview::markdown::embed::FrameMeta::split(&s).0)
        .unwrap_or_default()
}

static WAKE: OnceLock<Box<dyn Fn() + Send + Sync>> = OnceLock::new();

/// 唤醒主循环（网页视图状态变化后请求重绘）。
pub(crate) fn wake() {
    if let Some(wake) = WAKE.get() {
        wake();
    }
}

/// 设置「页面回报了新高度」时唤醒主循环的回调（应用启动时设置一次）。
pub(crate) fn set_waker(wake: impl Fn() + Send + Sync + 'static) {
    let _ = WAKE.set(Box::new(wake));
}

/// 按本帧画到的嵌入块摆放网页视图。`enabled` 为假（插件关闭）时全部回收。
pub(crate) fn sync(window: &Window, slots: &[EmbedAt], enabled: bool) {
    let Some(view) = super::ns_view(window) else {
        return;
    };
    ENTRIES.with_borrow_mut(|entries| {
        if !enabled {
            entries.clear();
            return;
        }
        // SAFETY: 主线程；`view` 是存活的内容视图。
        let (flipped, height): (bool, f64) = unsafe {
            let flipped: Bool = msg_send![view, isFlipped];
            let bounds: CGRect = msg_send![view, bounds];
            (flipped.as_bool(), bounds.size.height)
        };
        let mut seen = HashSet::new();
        for slot in slots.iter().filter(|s| !s.heavy) {
            let visible = slot.rect.intersect(slot.clip);
            if visible.w <= 1.0 || visible.h <= 1.0 {
                continue;
            }
            if let std::collections::hash_map::Entry::Vacant(e) = entries.entry(slot.key) {
                let Some(source) = momark_preview::markdown::embed::source(slot.key) else {
                    continue;
                };
                let (_, html) = momark_preview::markdown::embed::FrameMeta::split(&source);
                if let Some(entry) = create(view, slot.key, html) {
                    e.insert(entry);
                } else {
                    continue;
                }
            }
            let Some(entry) = entries.get_mut(&slot.key) else {
                continue;
            };
            seen.insert(slot.key);
            entry.unseen = 0;
            // 容器：可见部分（父视图坐标）；网页视图：整块，位置相对容器。
            let to_parent = |x: f32, y: f32, w: f32, h: f32| -> CGRect {
                let y = if flipped {
                    f64::from(y)
                } else {
                    height - f64::from(y + h)
                };
                CGRect::new(
                    CGPoint::new(f64::from(x), y),
                    CGSize::new(f64::from(w), f64::from(h)),
                )
            };
            let container = to_parent(visible.x, visible.y, visible.w, visible.h);
            let wx = slot.rect.x - visible.x;
            let wy_top = slot.rect.y - visible.y;
            // 容器是普通 NSView（不翻转，原点在左下），与父视图是否翻转无关。
            let web_y = f64::from(visible.h) - f64::from(wy_top + slot.rect.h);
            let web = CGRect::new(
                CGPoint::new(f64::from(wx), web_y),
                CGSize::new(f64::from(slot.rect.w), f64::from(slot.rect.h)),
            );
            entry.size = (slot.rect.w, slot.rect.h);
            let zoom = current_meta(slot.key)
                .z
                .map_or(1.0, |z| f64::from(z).clamp(ZOOM_MIN, ZOOM_MAX));
            if (zoom - entry.zoom).abs() > 1e-3 {
                set_zoom(entry, zoom);
            }
            let dragging = DRAG.with_borrow(|d| d.as_ref().is_some_and(|d| d.key == slot.key));
            // `MOMARK_EMBED_SHELL=1`：开发时让外壳常驻，便于截图核对（与 `MOMARK_OPEN_PANEL` 同类）。
            let pinned = std::env::var_os("MOMARK_EMBED_SHELL").is_some();
            let show_shell = entry.hovered || dragging || pinned;
            // 工具条与手柄（容器坐标，原点在左下）：贴块的右下角。
            let block_right = f64::from(wx) + f64::from(slot.rect.w);
            let toolbar = CGRect::new(
                CGPoint::new(
                    block_right - TOOLBAR_INSET.0 - TOOLBAR.0,
                    web_y + TOOLBAR_INSET.1,
                ),
                CGSize::new(TOOLBAR.0, TOOLBAR.1),
            );
            let grip = CGRect::new(
                CGPoint::new(block_right - GRIP, web_y),
                CGSize::new(GRIP, GRIP),
            );
            // SAFETY: 主线程；视图对象由本模块持有。
            unsafe {
                let _: () = msg_send![&*entry.container, setFrame: container];
                let _: () = msg_send![&*entry.web, setFrame: web];
                let _: () = msg_send![&*entry.shell.toolbar, setFrame: toolbar];
                let _: () = msg_send![&*entry.shell.resizer, setFrame: grip];
                let _: () = msg_send![&*entry.shell.toolbar, setHidden: !show_shell];
                let _: () = msg_send![&*entry.shell.resizer, setHidden: !show_shell];
                if !entry.shown {
                    let _: () = msg_send![&*entry.container, setHidden: false];
                    entry.shown = true;
                }
            }
        }
        for (key, entry) in entries.iter_mut() {
            if seen.contains(key) {
                continue;
            }
            entry.unseen += 1;
            if entry.shown {
                // SAFETY: 主线程。
                unsafe {
                    let _: () = msg_send![&*entry.container, setHidden: true];
                }
                entry.shown = false;
            }
        }
        entries.retain(|_, e| e.unseen < RECYCLE_AFTER_FRAMES);
    });
}

fn create(parent: &AnyObject, key: u64, html: &str) -> Option<Entry> {
    let page = CString::new(format!("{BASE_STYLE}{html}").replace('\0', "")).ok()?;
    // SAFETY: 主线程；WebKit 已链接。
    unsafe {
        let config: Retained<AnyObject> = msg_send![class!(WKWebViewConfiguration), new];
        let store: Retained<AnyObject> =
            msg_send![class!(WKWebsiteDataStore), nonPersistentDataStore];
        let _: () = msg_send![&*config, setWebsiteDataStore: &*store];
        let controller: Retained<AnyObject> = msg_send![&*config, userContentController];
        let script: Allocated<AnyObject> = msg_send![class!(WKUserScript), alloc];
        let script: Retained<AnyObject> = msg_send![
            script,
            initWithSource: &*ns_string(REPORT_HEIGHT),
            injectionTime: 1isize,
            forMainFrameOnly: true
        ];
        let _: () = msg_send![&*controller, addUserScript: &*script];
        let handler = height_handler(key);
        let _: () = msg_send![&*controller, addScriptMessageHandler: &*handler, name: &*ns_string(c"momarkHeight")];

        let zero = CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(10.0, 10.0));
        let web: Allocated<AnyObject> = msg_send![class!(WKWebView), alloc];
        let web: Retained<AnyObject> = msg_send![web, initWithFrame: zero, configuration: &*config];
        let no: Retained<AnyObject> = msg_send![class!(NSNumber), numberWithBool: false];
        let _: () = msg_send![&*web, setValue: &*no, forKey: &*ns_string(c"drawsBackground")];
        let delegate = navigation_delegate();
        let _: () = msg_send![&*web, setNavigationDelegate: &*delegate];
        let _: () = msg_send![&*web, setUIDelegate: &*delegate];

        let container: Allocated<AnyObject> = msg_send![class!(NSView), alloc];
        let container: Retained<AnyObject> = msg_send![container, initWithFrame: zero];
        let _: () = msg_send![&*container, setWantsLayer: true];
        let responds: Bool = msg_send![&*container, respondsToSelector: sel!(setClipsToBounds:)];
        if responds.as_bool() {
            let _: () = msg_send![&*container, setClipsToBounds: true];
        }
        let _: () = msg_send![&*container, addSubview: &*web];
        let shell = build_shell(&container, key);
        let _: () = msg_send![parent, addSubview: &*container];

        let _: *mut AnyObject =
            msg_send![&*web, loadHTMLString: &*ns_string(&page), baseURL: ptr::null::<AnyObject>()];
        Some(Entry {
            container,
            web,
            controller,
            _delegate: delegate,
            shell,
            zoom: 1.0,
            size: (0.0, 0.0),
            hovered: false,
            unseen: 0,
            shown: true,
        })
    }
}

fn ns_string(text: &CStr) -> Retained<AnyObject> {
    // SAFETY: `text` 是合法的以 NUL 结尾的 UTF-8。
    unsafe { msg_send![class!(NSString), stringWithUTF8String: text.as_ptr()] }
}

/// 接收页面高度消息的对象：实例变量里存嵌入块的键。
fn height_handler(key: u64) -> Retained<AnyObject> {
    const KEY: &CStr = c"momarkKey";

    extern "C" fn received(this: &AnyObject, _: Sel, _: *mut AnyObject, message: *mut AnyObject) {
        let Some(ivar) = this.class().instance_variable(KEY) else {
            return;
        };
        // SAFETY: 实例变量在创建时写入；WebKit 传入存活的 WKScriptMessage；只接受 NSNumber。
        unsafe {
            let key = *ivar.load::<u64>(this);
            let body: *mut AnyObject = msg_send![message, body];
            let Some(body) = NonNull::new(body) else {
                return;
            };
            let is_number: Bool = msg_send![body.as_ref(), isKindOfClass: class!(NSNumber)];
            if !is_number.as_bool() {
                return;
            }
            let h: f64 = msg_send![body.as_ref(), doubleValue];
            // 页面报的是缩放前的 CSS 像素；放大后实际占的高度跟着放大。
            let zoom = ENTRIES.with_borrow(|e| e.get(&key).map_or(1.0, |e| e.zoom));
            let h = (h * zoom).clamp(MIN_HEIGHT, MAX_HEIGHT) as f32;
            if momark_preview::markdown::embed::set_height(key, h)
                && let Some(wake) = WAKE.get()
            {
                wake();
            }
        }
    }

    static CLASS: OnceLock<&'static AnyClass> = OnceLock::new();
    let class = CLASS.get_or_init(|| {
        let mut builder =
            ClassBuilder::new(c"MomarkEmbedHeightHandler", class!(NSObject)).expect("只注册一次");
        builder.add_ivar::<u64>(KEY);
        // SAFETY: 签名与 `-userContentController:didReceiveScriptMessage:` 一致。
        unsafe {
            builder.add_method(
                sel!(userContentController:didReceiveScriptMessage:),
                received as extern "C" fn(_, _, _, _),
            );
        }
        builder.register()
    });
    // SAFETY: 类继承自 NSObject；实例变量类型为 u64。
    unsafe {
        let obj: Allocated<AnyObject> = msg_send![*class, alloc];
        let obj: Retained<AnyObject> = msg_send![obj, init];
        if let Some(ivar) = class.instance_variable(KEY) {
            ivar.load_ptr::<u64>(&obj).write(key);
        }
        obj
    }
}

/// 用系统默认浏览器打开 `url`（NSURL）。只放行 http、https、mailto。
///
/// # Safety
///
/// 主线程；`url` 为空或存活的 NSURL。
unsafe fn open_externally(url: *mut AnyObject) {
    let Some(url) = NonNull::new(url) else { return };
    // SAFETY: 见函数约定。
    unsafe {
        let scheme: *mut AnyObject = msg_send![url.as_ref(), scheme];
        let Some(scheme) = NonNull::new(scheme) else {
            return;
        };
        let utf8: *const std::ffi::c_char = msg_send![scheme.as_ref(), UTF8String];
        if utf8.is_null() {
            return;
        }
        let scheme = CStr::from_ptr(utf8).to_string_lossy().to_ascii_lowercase();
        if !matches!(scheme.as_str(), "http" | "https" | "mailto") {
            return;
        }
        let workspace: *mut AnyObject = msg_send![class!(NSWorkspace), sharedWorkspace];
        let _: Bool = msg_send![workspace, openURL: url.as_ptr()];
    }
}

/// 导航与界面代理：拦截链接点击与新窗口，改由系统浏览器打开。
fn navigation_delegate() -> Retained<AnyObject> {
    /// `WKNavigationTypeLinkActivated`。
    const LINK_ACTIVATED: isize = 0;
    /// `WKNavigationActionPolicyCancel` / `Allow`。
    const CANCEL: isize = 0;
    const ALLOW: isize = 1;

    extern "C" fn decide(
        _: &AnyObject,
        _: Sel,
        _: *mut AnyObject,
        action: *mut AnyObject,
        handler: &block2::Block<dyn Fn(isize)>,
    ) {
        // SAFETY: WebKit 传入存活的 WKNavigationAction；主线程。
        let policy = unsafe {
            match NonNull::new(action) {
                Some(action) => {
                    let kind: isize = msg_send![action.as_ref(), navigationType];
                    let target: *mut AnyObject = msg_send![action.as_ref(), targetFrame];
                    let main = NonNull::new(target).is_some_and(|f| {
                        let main: Bool = msg_send![f.as_ref(), isMainFrame];
                        main.as_bool()
                    });
                    if kind == LINK_ACTIVATED && (main || target.is_null()) {
                        let request: *mut AnyObject = msg_send![action.as_ref(), request];
                        if let Some(request) = NonNull::new(request) {
                            let url: *mut AnyObject = msg_send![request.as_ref(), URL];
                            open_externally(url);
                        }
                        CANCEL
                    } else {
                        ALLOW
                    }
                }
                None => ALLOW,
            }
        };
        handler.call((policy,));
    }

    extern "C" fn create_web_view(
        _: &AnyObject,
        _: Sel,
        _: *mut AnyObject,
        _: *mut AnyObject,
        action: *mut AnyObject,
        _: *mut AnyObject,
    ) -> *mut AnyObject {
        // `target=_blank` 与 `window.open`：不开新网页视图，交给系统浏览器。
        // SAFETY: WebKit 传入存活的 WKNavigationAction；主线程。
        unsafe {
            if let Some(action) = NonNull::new(action) {
                let request: *mut AnyObject = msg_send![action.as_ref(), request];
                if let Some(request) = NonNull::new(request) {
                    let url: *mut AnyObject = msg_send![request.as_ref(), URL];
                    open_externally(url);
                }
            }
        }
        ptr::null_mut()
    }

    static CLASS: OnceLock<&'static AnyClass> = OnceLock::new();
    let class = CLASS.get_or_init(|| {
        let mut builder = ClassBuilder::new(c"MomarkEmbedNavigationDelegate", class!(NSObject))
            .expect("只注册一次");
        // SAFETY: 签名分别与 `-webView:decidePolicyForNavigationAction:decisionHandler:`、
        // `-webView:createWebViewWithConfiguration:forNavigationAction:windowFeatures:` 一致。
        unsafe {
            builder.add_method(
                sel!(webView:decidePolicyForNavigationAction:decisionHandler:),
                decide as extern "C" fn(_, _, _, _, _),
            );
            builder.add_method(
                sel!(webView:createWebViewWithConfiguration:forNavigationAction:windowFeatures:),
                create_web_view as extern "C" fn(_, _, _, _, _, _) -> _,
            );
        }
        builder.register()
    });
    // SAFETY: 类继承自 NSObject。
    unsafe { msg_send![*class, new] }
}

/// 设置内容缩放（`pageZoom`，macOS 11 起）并刷新百分比。
fn set_zoom(entry: &mut Entry, zoom: f64) {
    entry.zoom = zoom;
    // SAFETY: 主线程；视图对象由本模块持有。
    unsafe {
        let responds: Bool = msg_send![&*entry.web, respondsToSelector: sel!(setPageZoom:)];
        if responds.as_bool() {
            let _: () = msg_send![&*entry.web, setPageZoom: zoom];
        }
        let text = format!("{}%", (zoom * 100.0).round() as i64);
        set_button_title(&entry.shell.percent, &text);
    }
}

/// 按钮文字：白色 12px（工具条是深色底）。
///
/// # Safety
///
/// 主线程；`button` 是存活的 `NSButton`。
unsafe fn set_button_title(button: &AnyObject, text: &str) {
    let Ok(text) = CString::new(text) else { return };
    // SAFETY: 见函数约定。
    unsafe {
        let font: Retained<AnyObject> = msg_send![class!(NSFont), systemFontOfSize: 12.0f64];
        let white: Retained<AnyObject> = msg_send![class!(NSColor), whiteColor];
        let keys = [ns_string(c"NSFont"), ns_string(c"NSColor")];
        let values = [font, white];
        let key_ptrs: Vec<*const AnyObject> = keys.iter().map(|k| &**k as *const _).collect();
        let value_ptrs: Vec<*const AnyObject> = values.iter().map(|v| &**v as *const _).collect();
        let attrs: Retained<AnyObject> = msg_send![
            class!(NSDictionary),
            dictionaryWithObjects: value_ptrs.as_ptr(),
            forKeys: key_ptrs.as_ptr(),
            count: 2usize
        ];
        let title: Allocated<AnyObject> = msg_send![class!(NSAttributedString), alloc];
        let title: Retained<AnyObject> =
            msg_send![title, initWithString: &*ns_string(&text), attributes: &*attrs];
        let _: () = msg_send![button, setAttributedTitle: &*title];
    }
}

/// 建悬停外壳：工具条（− / 百分比 / +）、右下角拖拽手柄，以及鼠标进出的跟踪区。
fn build_shell(container: &AnyObject, key: u64) -> Shell {
    let target = shell_target(key);
    // SAFETY: 主线程；AppKit 已加载。
    unsafe {
        let zero = CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(10.0, 10.0));
        let toolbar: Allocated<AnyObject> = msg_send![class!(NSView), alloc];
        let toolbar: Retained<AnyObject> = msg_send![toolbar, initWithFrame: zero];
        let _: () = msg_send![&*toolbar, setWantsLayer: true];
        let layer: *mut AnyObject = msg_send![&*toolbar, layer];
        if let Some(layer) = NonNull::new(layer) {
            let bg: Retained<AnyObject> = msg_send![
                class!(NSColor),
                colorWithSRGBRed: 0.0f64, green: 0.0f64, blue: 0.0f64, alpha: 0.62f64
            ];
            let cg: *mut AnyObject = msg_send![&*bg, CGColor];
            let _: () = msg_send![layer.as_ref(), setBackgroundColor: cg];
            let _: () = msg_send![layer.as_ref(), setCornerRadius: 6.0f64];
        }
        let button = |title: &str, action: Sel, x: f64, w: f64| -> Retained<AnyObject> {
            let b: Retained<AnyObject> = msg_send![
                class!(NSButton),
                buttonWithTitle: &*ns_string(&CString::new(title).unwrap_or_default()),
                target: &*target,
                action: action
            ];
            let _: () = msg_send![&*b, setBordered: false];
            let frame = CGRect::new(CGPoint::new(x, 3.0), CGSize::new(w, 20.0));
            let _: () = msg_send![&*b, setFrame: frame];
            set_button_title(&b, title);
            let _: () = msg_send![&*toolbar, addSubview: &*b];
            b
        };
        let _out = button("−", sel!(momarkZoomOut:), 6.0, 20.0);
        let percent = button("100%", sel!(momarkZoomReset:), 28.0, 44.0);
        let _in = button("+", sel!(momarkZoomIn:), 74.0, 20.0);
        let _: () = msg_send![&*toolbar, setHidden: true];
        let _: () = msg_send![container, addSubview: &*toolbar];

        let resizer = resizer_view(key);
        let _: () = msg_send![&*resizer, setHidden: true];
        let _: () = msg_send![container, addSubview: &*resizer];

        // NSTrackingMouseEnteredAndExited | NSTrackingActiveAlways | NSTrackingInVisibleRect。
        let options: usize = 0x01 | 0x80 | 0x200;
        let area: Allocated<AnyObject> = msg_send![class!(NSTrackingArea), alloc];
        let area: Retained<AnyObject> = msg_send![
            area,
            initWithRect: zero,
            options: options,
            owner: &*target,
            userInfo: ptr::null::<AnyObject>()
        ];
        let _: () = msg_send![container, addTrackingArea: &*area];
        Shell {
            toolbar,
            percent,
            resizer,
            _target: target,
            _tracking: area,
        }
    }
}

/// 工具条按钮与跟踪区的回调对象：实例变量里存嵌入块的键。
fn shell_target(key: u64) -> Retained<AnyObject> {
    const KEY: &CStr = c"momarkKey";
    fn key_of(this: &AnyObject) -> Option<u64> {
        let ivar = this.class().instance_variable(KEY)?;
        // SAFETY: 实例变量在创建时写入，类型为 u64。
        Some(unsafe { *ivar.load::<u64>(this) })
    }
    fn zoom(this: &AnyObject, change: impl Fn(f64) -> f64) {
        let Some(key) = key_of(this) else { return };
        let edit = ENTRIES.with_borrow_mut(|entries| {
            let entry = entries.get_mut(&key)?;
            let next = change(entry.zoom).clamp(ZOOM_MIN, ZOOM_MAX);
            set_zoom(entry, next);
            let mut meta = current_meta(key);
            if (next - 1.0).abs() < 1e-3 && change(2.0) == 1.0 {
                // 点百分比复位：同 1.x 回到 100% 并去掉尺寸。
                meta = momark_preview::markdown::embed::FrameMeta::default();
            } else {
                // 同 1.x：第一次缩放时把块的大小定住，内容在固定的框里缩放。
                meta.w = meta.w.or(Some(entry.size.0.round() as u32));
                meta.h = meta.h.or(Some(entry.size.1.round() as u32));
                meta.z = Some(((next * 100.0).round() / 100.0) as f32);
            }
            Some(MetaEdit { key, meta })
        });
        if let Some(edit) = edit {
            EDITS.with_borrow_mut(|e| e.push(edit));
            wake();
        }
    }
    extern "C" fn zoom_in(this: &AnyObject, _: Sel, _: *mut AnyObject) {
        zoom(this, |z| z * ZOOM_STEP);
    }
    extern "C" fn zoom_out(this: &AnyObject, _: Sel, _: *mut AnyObject) {
        zoom(this, |z| z / ZOOM_STEP);
    }
    extern "C" fn zoom_reset(this: &AnyObject, _: Sel, _: *mut AnyObject) {
        zoom(this, |_| 1.0);
    }
    fn hover(this: &AnyObject, on: bool) {
        let Some(key) = key_of(this) else { return };
        ENTRIES.with_borrow_mut(|entries| {
            if let Some(entry) = entries.get_mut(&key) {
                entry.hovered = on;
            }
        });
        wake();
    }
    extern "C" fn entered(this: &AnyObject, _: Sel, _: *mut AnyObject) {
        hover(this, true);
    }
    extern "C" fn exited(this: &AnyObject, _: Sel, _: *mut AnyObject) {
        hover(this, false);
    }

    static CLASS: OnceLock<&'static AnyClass> = OnceLock::new();
    let class = CLASS.get_or_init(|| {
        let mut builder =
            ClassBuilder::new(c"MomarkEmbedShellTarget", class!(NSObject)).expect("只注册一次");
        builder.add_ivar::<u64>(KEY);
        // SAFETY: 签名均为 `-(void)xxx:(id)sender`。
        unsafe {
            builder.add_method(sel!(momarkZoomIn:), zoom_in as extern "C" fn(_, _, _));
            builder.add_method(sel!(momarkZoomOut:), zoom_out as extern "C" fn(_, _, _));
            builder.add_method(sel!(momarkZoomReset:), zoom_reset as extern "C" fn(_, _, _));
            builder.add_method(sel!(mouseEntered:), entered as extern "C" fn(_, _, _));
            builder.add_method(sel!(mouseExited:), exited as extern "C" fn(_, _, _));
        }
        builder.register()
    });
    // SAFETY: 类继承自 NSObject；实例变量类型为 u64。
    unsafe {
        let obj: Allocated<AnyObject> = msg_send![*class, alloc];
        let obj: Retained<AnyObject> = msg_send![obj, init];
        if let Some(ivar) = class.instance_variable(KEY) {
            ivar.load_ptr::<u64>(&obj).write(key);
        }
        obj
    }
}

/// 右下角拖拽手柄：L 形灰色直角边，按住拖动改块的宽高（同 1.x 最小 240×160），松手写回尺寸注释。
fn resizer_view(key: u64) -> Retained<AnyObject> {
    const KEY: &CStr = c"momarkKey";
    fn key_of(this: &AnyObject) -> Option<u64> {
        let ivar = this.class().instance_variable(KEY)?;
        // SAFETY: 实例变量在创建时写入，类型为 u64。
        Some(unsafe { *ivar.load::<u64>(this) })
    }
    fn location(event: *mut AnyObject) -> Option<CGPoint> {
        let event = NonNull::new(event)?;
        // SAFETY: AppKit 传入存活的 NSEvent。
        Some(unsafe { msg_send![event.as_ref(), locationInWindow] })
    }
    extern "C" fn down(this: &AnyObject, _: Sel, event: *mut AnyObject) {
        let (Some(key), Some(start)) = (key_of(this), location(event)) else {
            return;
        };
        let size = ENTRIES.with_borrow(|e| e.get(&key).map(|e| e.size));
        if let Some(size) = size {
            DRAG.with_borrow_mut(|d| *d = Some(Drag { key, start, size }));
        }
    }
    extern "C" fn dragged(_: &AnyObject, _: Sel, event: *mut AnyObject) {
        let Some(now) = location(event) else { return };
        let Some((key, size)) = DRAG.with_borrow(|d| {
            d.as_ref().map(|d| {
                // 窗口坐标原点在左下：向下拖 y 变小，高度变大。
                let w = d.size.0 + (now.x - d.start.x) as f32;
                let h = d.size.1 + (d.start.y - now.y) as f32;
                (d.key, (w.max(DRAG_MIN.0), h.max(DRAG_MIN.1)))
            })
        }) else {
            return;
        };
        if momark_preview::markdown::embed::set_dragging(key, Some(size)) {
            wake();
        }
    }
    extern "C" fn up(_: &AnyObject, _: Sel, _: *mut AnyObject) {
        let Some(drag) = DRAG.with_borrow_mut(Option::take) else {
            return;
        };
        let Some((w, h)) = momark_preview::markdown::embed::dragging(drag.key) else {
            return;
        };
        let mut meta = current_meta(drag.key);
        meta.w = Some(w.round() as u32);
        meta.h = Some(h.round() as u32);
        EDITS.with_borrow_mut(|e| {
            e.push(MetaEdit {
                key: drag.key,
                meta,
            })
        });
        wake();
    }
    extern "C" fn draw(this: &AnyObject, _: Sel, _: CGRect) {
        // SAFETY: AppKit 在主线程、视图的绘制上下文里调用。
        unsafe {
            let bounds: CGRect = msg_send![this, bounds];
            let (w, h) = (bounds.size.width, bounds.size.height);
            let color: Retained<AnyObject> =
                msg_send![class!(NSColor), colorWithWhite: 0.5f64, alpha: 0.9f64];
            let _: () = msg_send![&*color, setStroke];
            let path: Retained<AnyObject> = msg_send![class!(NSBezierPath), bezierPath];
            let _: () = msg_send![&*path, setLineWidth: 3.0f64];
            let _: () = msg_send![&*path, moveToPoint: CGPoint::new(w - 1.5, h - 2.0)];
            let _: () = msg_send![&*path, lineToPoint: CGPoint::new(w - 1.5, 1.5)];
            let _: () = msg_send![&*path, lineToPoint: CGPoint::new(2.0, 1.5)];
            let _: () = msg_send![&*path, stroke];
        }
    }
    extern "C" fn first_mouse(_: &AnyObject, _: Sel, _: *mut AnyObject) -> Bool {
        Bool::YES
    }
    extern "C" fn cursor_rects(this: &AnyObject, _: Sel) {
        // SAFETY: 主线程；对角缩放光标是私有方法，先确认存在，否则用十字光标。
        unsafe {
            let bounds: CGRect = msg_send![this, bounds];
            let private = sel!(_windowResizeNorthWestSouthEastCursor);
            let has: Bool = msg_send![class!(NSCursor), respondsToSelector: private];
            let cursor: *mut AnyObject = if has.as_bool() {
                msg_send![class!(NSCursor), _windowResizeNorthWestSouthEastCursor]
            } else {
                msg_send![class!(NSCursor), crosshairCursor]
            };
            let _: () = msg_send![this, addCursorRect: bounds, cursor: cursor];
        }
    }

    static CLASS: OnceLock<&'static AnyClass> = OnceLock::new();
    let class = CLASS.get_or_init(|| {
        let mut builder =
            ClassBuilder::new(c"MomarkEmbedResizer", class!(NSView)).expect("只注册一次");
        builder.add_ivar::<u64>(KEY);
        // SAFETY: 签名分别与 NSResponder/NSView 的对应方法一致。
        unsafe {
            builder.add_method(sel!(mouseDown:), down as extern "C" fn(_, _, _));
            builder.add_method(sel!(mouseDragged:), dragged as extern "C" fn(_, _, _));
            builder.add_method(sel!(mouseUp:), up as extern "C" fn(_, _, _));
            builder.add_method(sel!(drawRect:), draw as extern "C" fn(_, _, _));
            builder.add_method(
                sel!(acceptsFirstMouse:),
                first_mouse as extern "C" fn(_, _, _) -> _,
            );
            builder.add_method(sel!(resetCursorRects), cursor_rects as extern "C" fn(_, _));
        }
        builder.register()
    });
    // SAFETY: 类继承自 NSView；实例变量类型为 u64。
    unsafe {
        let obj: Allocated<AnyObject> = msg_send![*class, alloc];
        let zero = CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(GRIP, GRIP));
        let obj: Retained<AnyObject> = msg_send![obj, initWithFrame: zero];
        if let Some(ivar) = class.instance_variable(KEY) {
            ivar.load_ptr::<u64>(&obj).write(key);
        }
        obj
    }
}
