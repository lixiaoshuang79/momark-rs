//! 墨记：右栏网页（浏览器面板插件）的系统网页视图宿主（macOS `WKWebView`）。
//!
//! - 每个网页页签一个 WKWebView，按页签编号保留；只有当前页显示，切页不重新加载；
//! - 使用默认（持久）数据存储：登录状态跨重启保留，与 1.x 右栏网页一致；
//! - 每次同步执行待办指令（打开、后退、前进、刷新），设置缩放，读回地址、标题与加载状态；
//! - 页面开始、完成加载时唤醒主循环，状态栏与页签随之刷新；`target=_blank` 在当前页打开。
//!
//! 只在主线程调用。

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::ffi::CStr;
use std::ptr::{self, NonNull};
use std::sync::OnceLock;

use objc2::rc::{Allocated, Retained};
use objc2::runtime::{AnyClass, AnyObject, Bool, ClassBuilder, Sel};
use objc2::{class, msg_send, sel};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use momark_render::Rect;
use winit::window::Window;

use crate::app::right_panel::{WebCommand, WebPage};

struct View {
    web: Retained<AnyObject>,
    /// 分隔条热区压在网页上的那一段：透明隔板，命中测试交还给父视图（winit 的内容视图）。
    shield: Retained<AnyObject>,
    menu: Option<MenuOverlay>,
    _delegate: Retained<AnyObject>,
    shown: bool,
    /// 当前已下发给 `customUserAgent` 的移动端样式状态，避免每帧重复设置。
    mobile: bool,
    /// 「适应宽度」最近一次测量时的面板宽度（逻辑像素）；面板宽度变化时重新测量，`None`
    /// 表示尚未测量过或适应宽度已关闭。
    fit_measured_width: Option<f32>,
}

/// 移动端样式使用的 User-Agent：iPhone Safari（同 1.x round16）。
///
/// `setCustomUserAgent` 只影响之后发出的请求，下发后需要重新加载才生效（由
/// [`crate::app::App::run_web_menu`] 在切换时一并派发 [`WebCommand::Reload`]）。
const MOBILE_USER_AGENT: &CStr = c"Mozilla/5.0 (iPhone; CPU iPhone OS 17_5 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.5 Mobile/15E148 Safari/604.1";

/// 「适应宽度」测量脚本：返回「视口宽 / 内容宽」的比例（≤1 表示内容溢出；量不到时退回 1，
/// 不改变当前缩放）。
const FIT_WIDTH_SCRIPT: &CStr = c"(function(){\n  try {\n    var se = document.scrollingElement || document.documentElement;\n    var body = document.body;\n    var contentWidth = Math.max(se.scrollWidth, body ? body.scrollWidth : 0, window.innerWidth);\n    return window.innerWidth / contentWidth;\n  } catch (e) { return 1; }\n})();";

impl Drop for View {
    fn drop(&mut self) {
        // SAFETY: 主线程；先停止加载再移出视图层级，分隔条隔板一并移除。
        unsafe {
            let _: () = msg_send![&*self.web, stopLoading];
            let _: () = msg_send![&*self.web, removeFromSuperview];
            let _: () = msg_send![&*self.shield, removeFromSuperview];
        }
    }
}

thread_local! {
    static VIEWS: RefCell<HashMap<u64, View>> = RefCell::new(HashMap::new());
    /// 「适应宽度」异步测量换算出的新缩放，按页签编号暂存；下一次同步时取走写入
    /// [`WebPage::zoom`] 并清除。测量请求与应用之间页面可能已被关闭，取走前按存活页签过滤。
    static FIT_RESULTS: RefCell<HashMap<u64, f32>> = RefCell::new(HashMap::new());
}

/// 按本帧的页签与内容区摆放网页视图，执行待办指令并读回状态。`content` 为 `None`（面板收起、
/// 切到别的档或插件关闭）时全部隐藏；页签被关掉的网页视图销毁。
pub(crate) fn sync(
    window: &Window,
    pages: &mut [WebPage],
    active: usize,
    content: Option<Rect>,
    divider: Rect,
    menu: Option<&MenuLayer>,
) {
    let Some(parent) = super::ns_view(window) else {
        return;
    };
    VIEWS.with_borrow_mut(|views| {
        let alive: HashSet<u64> = pages.iter().map(|p| p.id).collect();
        views.retain(|id, _| alive.contains(id));
        // SAFETY: 主线程；`parent` 是存活的内容视图。
        let (flipped, height): (bool, f64) = unsafe {
            let flipped: Bool = msg_send![parent, isFlipped];
            let bounds: CGRect = msg_send![parent, bounds];
            (flipped.as_bool(), bounds.size.height)
        };
        for (index, page) in pages.iter_mut().enumerate() {
            let show = content.is_some() && index == active;
            if let std::collections::hash_map::Entry::Vacant(e) = views.entry(page.id) {
                if !show && page.pending.is_none() {
                    continue;
                }
                let Some(view) = create(parent) else { continue };
                e.insert(view);
            }
            let Some(view) = views.get_mut(&page.id) else {
                continue;
            };
            // 异步测量的适应宽度换算结果（可能是之前某帧发起的）：先落到 zoom，再决定是否要
            // 下发 `setPageZoom` 以及是否需要因宽度变化而重新测量。
            if let Some(zoom) = FIT_RESULTS.with_borrow_mut(|m| m.remove(&page.id)) && page.fit_width {
                page.zoom = zoom;
            }
            // 菜单关闭或切换页签，立即移走原生前景层，将指针事件交还给网页。
            if !show || menu.is_none() {
                view.menu = None;
            }
            // SAFETY: 主线程；网页视图由本模块持有。
            unsafe {
                // 先改 User-Agent 再执行待办指令：切换移动端样式时会一并派发重新加载，
                // UA 需要在那次加载发出前就已生效。
                if view.mobile != page.mobile {
                    let ua = if page.mobile {
                        Some(ns_string(MOBILE_USER_AGENT))
                    } else {
                        None
                    };
                    let _: () = msg_send![&*view.web, setCustomUserAgent: ua.as_deref()];
                    view.mobile = page.mobile;
                }
                if let Some(command) = page.pending.take() {
                    run(&view.web, &command);
                }
                let zoom: f64 = msg_send![&*view.web, pageZoom];
                if (zoom - f64::from(page.zoom)).abs() > 0.001 {
                    let _: () = msg_send![&*view.web, setPageZoom: f64::from(page.zoom)];
                }
                read_state(&view.web, page);
                match (show, content) {
                    (true, Some(rect)) => {
                        let y = if flipped {
                            f64::from(rect.y)
                        } else {
                            height - f64::from(rect.y + rect.h)
                        };
                        let frame = CGRect::new(
                            CGPoint::new(f64::from(rect.x), y),
                            CGSize::new(f64::from(rect.w), f64::from(rect.h)),
                        );
                        let _: () = msg_send![&*view.web, setFrame: frame];
                        if !view.shown {
                            let _: () = msg_send![&*view.web, setHidden: false];
                            view.shown = true;
                        }
                        // 分隔条热区与网页内容区的交集：压住的那一段让鼠标事件透传给编辑器，
                        // 其余网页照常接收点击、选中与滚动。
                        let strip = divider.intersect(rect);
                        if strip.w > 0.0 && strip.h > 0.0 {
                            let y = if flipped {
                                f64::from(strip.y)
                            } else {
                                height - f64::from(strip.bottom())
                            };
                            let frame = CGRect::new(
                                CGPoint::new(f64::from(strip.x), y),
                                CGSize::new(f64::from(strip.w), f64::from(strip.h)),
                            );
                            let _: () = msg_send![&*view.shield, setFrame: frame];
                            let _: () = msg_send![&*view.shield, setHidden: false];
                        } else {
                            let _: () = msg_send![&*view.shield, setHidden: true];
                        }
                        if let Some(menu) = menu {
                            let overlay = view.menu.get_or_insert_with(|| MenuOverlay::new(parent));
                            overlay.update(menu, flipped, height);
                        }
                        if page.fit_width {
                            if view.fit_measured_width != Some(rect.w) {
                                measure_fit_width(&view.web, page.id, page.zoom);
                                view.fit_measured_width = Some(rect.w);
                            }
                        } else {
                            view.fit_measured_width = None;
                        }
                    }
                    _ => {
                        if view.shown {
                            let _: () = msg_send![&*view.web, setHidden: true];
                            let _: () = msg_send![&*view.shield, setHidden: true];
                            view.shown = false;
                        }
                    }
                }
            }
        }
    });
}

/// 与 `WKWebView` 同级的透明前景图，只有菜单可见时才存在。网页在其下照常合成。
pub(crate) struct MenuLayer {
    pub image: momark_render::Image,
    pub rect: Rect,
    pub opacity: f32,
}

/// 把右栏「⋯」网页菜单画成透明前景图：挂载在 `WKWebView` 之上，网页画面不被遮住。
///
/// 画法由 `view` 层负责（见 [`crate::view::popup_menu::web::native`]）；绘制层只在这里被
/// 平台宿主调用一次，不反过来被 `app` 逻辑层直接引用，维持 `app` 不依赖 `view` 的边界。
pub(crate) fn native_overlay(
    app: &crate::App,
    renderer: &mut momark_render::Renderer,
) -> Option<MenuLayer> {
    crate::view::popup_menu::web::native(app, renderer)
}

/// 分隔条热区的透明隔板类：命中测试返回父视图，让悬停、按下和拖动都回到 winit 的内容视图，
/// 而不是被压在下面的网页视图接走（否则会选中网页文字）。
fn shield_class() -> &'static AnyClass {
    static CLASS: OnceLock<&'static AnyClass> = OnceLock::new();
    CLASS.get_or_init(|| {
        extern "C" fn hit(this: &AnyObject, _: Sel, _: CGPoint) -> *mut AnyObject {
            // SAFETY: AppKit 在主线程调用；父视图就是创建时传入的 winit 内容视图。
            unsafe { msg_send![this, superview] }
        }
        let mut builder =
            ClassBuilder::new(c"MoMarkDividerShield", class!(NSView)).expect("只注册一次");
        // SAFETY: 签名与 NSView 的 hitTest: 一致。
        unsafe { builder.add_method(sel!(hitTest:), hit as extern "C" fn(_, _, _) -> _); }
        builder.register()
    })
}

struct MenuOverlay(Retained<AnyObject>);

impl MenuOverlay {
    fn new(parent: &AnyObject) -> Self {
        // 菜单模态期间，菜单内、外的点击都交给原有 winit 事件路由，避免点穿到网页。
        extern "C" fn hit(this: &AnyObject, _: Sel, _: CGPoint) -> *mut AnyObject {
            // SAFETY: AppKit 在主线程调用；父视图就是创建时传入的 winit 内容视图。
            unsafe { msg_send![this, superview] }
        }
        static CLASS: OnceLock<&'static AnyClass> = OnceLock::new();
        let class = CLASS.get_or_init(|| {
            let mut builder = ClassBuilder::new(c"MoMarkWebMenuView", class!(NSImageView)).expect("只注册一次");
            // SAFETY: 签名与 NSView 的 hitTest: 一致。
            unsafe { builder.add_method(sel!(hitTest:), hit as extern "C" fn(_, _, _) -> _); }
            builder.register()
        });
        // SAFETY: 主线程创建独立图层，addSubview: 默认置于现有网页上方。
        unsafe {
            let overlay: Retained<AnyObject> = msg_send![*class, new];
            let _: () = msg_send![&*overlay, setWantsLayer: true];
            let _: () = msg_send![&*overlay, setImageScaling: 1usize]; // NSImageScaleAxesIndependently
            let _: () = msg_send![parent, addSubview: &*overlay];
            let window: *mut AnyObject = msg_send![parent, window];
            if !window.is_null() {
                let _: Bool = msg_send![window, makeFirstResponder: parent];
            }
            Self(overlay)
        }
    }

    fn update(&self, menu: &MenuLayer, flipped: bool, height: f64) {
        let r = menu.rect;
        let y = if flipped { f64::from(r.y) } else { height - f64::from(r.bottom()) };
        let bounds = CGRect::new(CGPoint::new(f64::from(r.x),y), CGSize::new(f64::from(r.w),f64::from(r.h)));
        let icon = super::MenuIcon { image: &menu.image, size: (r.w,r.h) };
        if let Some(image) = super::dialogs::icon_image(&icon) {
            // SAFETY: 主线程；NSImageView 持有 image，局部引用在 setImage: 后可释放。
            unsafe {
                let _: () = msg_send![&*self.0, setFrame: bounds];
                let _: () = msg_send![&*self.0, setImage: &*image];
                let _: () = msg_send![&*self.0, setAlphaValue: f64::from(menu.opacity)];
            }
        }
    }
}

impl Drop for MenuOverlay {
    fn drop(&mut self) {
        // SAFETY: 视图在主线程创建和释放。
        unsafe { let _: () = msg_send![&*self.0, removeFromSuperview]; }
    }
}

/// 销毁全部网页视图（插件关闭时）。
pub(crate) fn clear() {
    VIEWS.with_borrow_mut(HashMap::clear);
}

/// 适应宽度已开启时，异步量一次视口与内容的实际宽度比例，换算出新的缩放写入
/// [`FIT_RESULTS`]，供下一次 [`sync`] 落到对应页签的 [`WebPage::zoom`]。
///
/// 完成前维持旧缩放不跳变；脚本或换算失败（比例非正常数）时放弃，不写入结果。
///
/// # Safety
///
/// 主线程；`web` 是存活的 `WKWebView`。
unsafe fn measure_fit_width(web: &AnyObject, page_id: u64, current_zoom: f32) {
    // SAFETY: 见函数约定。
    unsafe {
        let script = ns_string(FIT_WIDTH_SCRIPT);
        let handler = block2::RcBlock::new(move |result: *mut AnyObject, error: *mut AnyObject| {
            if !error.is_null() {
                return;
            }
            // SAFETY: 完成回调在主线程触发；`result` 非空时按 WebKit 的约定是 NSNumber
            // （脚本只会返回一个数字）。
            let ratio = NonNull::new(result).and_then(|result| {
                let is_number: Bool = msg_send![result.as_ref(), isKindOfClass: class!(NSNumber)];
                is_number
                    .as_bool()
                    .then(|| -> f64 { msg_send![result.as_ref(), doubleValue] })
            });
            if let Some(ratio) = ratio.filter(|r| r.is_finite() && *r > 0.0) {
                let zoom = (f64::from(current_zoom) * ratio).clamp(0.25, 3.0) as f32;
                FIT_RESULTS.with_borrow_mut(|m| {
                    m.insert(page_id, zoom);
                });
                super::webview::wake();
            }
        });
        let _: () =
            msg_send![web, evaluateJavaScript: &*script, completionHandler: &*handler];
    }
}

/// # Safety
///
/// 主线程；`web` 是存活的 `WKWebView`。
unsafe fn run(web: &AnyObject, command: &WebCommand) {
    // SAFETY: 见函数约定。
    unsafe {
        match command {
            WebCommand::Load(url) => {
                let Ok(text) = std::ffi::CString::new(url.as_str()) else {
                    return;
                };
                let string = ns_string(&text);
                let nsurl: *mut AnyObject = msg_send![class!(NSURL), URLWithString: &*string];
                let Some(nsurl) = NonNull::new(nsurl) else {
                    return;
                };
                let request: *mut AnyObject =
                    msg_send![class!(NSURLRequest), requestWithURL: nsurl.as_ptr()];
                let _: *mut AnyObject = msg_send![web, loadRequest: request];
            }
            WebCommand::Back => {
                let _: *mut AnyObject = msg_send![web, goBack];
            }
            WebCommand::Forward => {
                let _: *mut AnyObject = msg_send![web, goForward];
            }
            WebCommand::Reload => {
                let _: *mut AnyObject = msg_send![web, reload];
            }
        }
    }
}

/// # Safety
///
/// 主线程；`web` 是存活的 `WKWebView`。
unsafe fn read_state(web: &AnyObject, page: &mut WebPage) {
    // SAFETY: 见函数约定。
    unsafe {
        let loading: Bool = msg_send![web, isLoading];
        let back: Bool = msg_send![web, canGoBack];
        let forward: Bool = msg_send![web, canGoForward];
        page.loading = loading.as_bool();
        page.can_back = back.as_bool();
        page.can_forward = forward.as_bool();
        let url: *mut AnyObject = msg_send![web, URL];
        if let Some(url) = NonNull::new(url) {
            let text: *mut AnyObject = msg_send![url.as_ref(), absoluteString];
            if let Some(s) = to_string(text) {
                page.url = s;
            }
        }
        let title: *mut AnyObject = msg_send![web, title];
        if let Some(s) = to_string(title) {
            page.title = s;
        }
    }
}

/// # Safety
///
/// `string` 为空或存活的 `NSString`。
unsafe fn to_string(string: *mut AnyObject) -> Option<String> {
    let string = NonNull::new(string)?;
    // SAFETY: 见函数约定。
    unsafe {
        let utf8: *const std::ffi::c_char = msg_send![string.as_ref(), UTF8String];
        (!utf8.is_null()).then(|| CStr::from_ptr(utf8).to_string_lossy().into_owned())
    }
}

fn create(parent: &AnyObject) -> Option<View> {
    // SAFETY: 主线程；WebKit 已由 `webview` 模块链接。
    unsafe {
        let config: Retained<AnyObject> = msg_send![class!(WKWebViewConfiguration), new];
        let zero = CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(10.0, 10.0));
        let web: Allocated<AnyObject> = msg_send![class!(WKWebView), alloc];
        let web: Retained<AnyObject> = msg_send![web, initWithFrame: zero, configuration: &*config];
        let _: () = msg_send![&*web, setAllowsBackForwardNavigationGestures: true];
        let delegate = delegate();
        let _: () = msg_send![&*web, setNavigationDelegate: &*delegate];
        let _: () = msg_send![&*web, setUIDelegate: &*delegate];
        let _: () = msg_send![parent, addSubview: &*web];
        // 隔板加在网页视图之后，始终压在它上方；未显示时隐藏。
        let shield: Retained<AnyObject> = msg_send![shield_class(), new];
        let _: () = msg_send![&*shield, setHidden: true];
        let _: () = msg_send![parent, addSubview: &*shield];
        Some(View {
            web,
            shield,
            menu: None,
            _delegate: delegate,
            shown: true,
            mobile: false,
            fit_measured_width: None,
        })
    }
}

fn ns_string(text: &CStr) -> Retained<AnyObject> {
    // SAFETY: `text` 是合法的以 NUL 结尾的 UTF-8。
    unsafe { msg_send![class!(NSString), stringWithUTF8String: text.as_ptr()] }
}

/// 导航代理：开始、完成、失败时唤醒主循环；`target=_blank` 在当前页打开。
fn delegate() -> Retained<AnyObject> {
    extern "C" fn changed(_: &AnyObject, _: Sel, _: *mut AnyObject, _: *mut AnyObject) {
        super::webview::wake();
    }
    extern "C" fn failed(
        _: &AnyObject,
        _: Sel,
        _: *mut AnyObject,
        _: *mut AnyObject,
        _: *mut AnyObject,
    ) {
        super::webview::wake();
    }
    extern "C" fn create_web_view(
        _: &AnyObject,
        _: Sel,
        web: *mut AnyObject,
        _: *mut AnyObject,
        action: *mut AnyObject,
        _: *mut AnyObject,
    ) -> *mut AnyObject {
        // SAFETY: WebKit 传入存活的对象；主线程。
        unsafe {
            if let (Some(web), Some(action)) = (NonNull::new(web), NonNull::new(action)) {
                let request: *mut AnyObject = msg_send![action.as_ref(), request];
                if !request.is_null() {
                    let _: *mut AnyObject = msg_send![web.as_ref(), loadRequest: request];
                }
            }
        }
        ptr::null_mut()
    }

    static CLASS: OnceLock<&'static AnyClass> = OnceLock::new();
    let class = CLASS.get_or_init(|| {
        let mut builder =
            ClassBuilder::new(c"MomarkBrowserDelegate", class!(NSObject)).expect("只注册一次");
        // SAFETY: 签名与 WKNavigationDelegate / WKUIDelegate 的对应方法一致。
        unsafe {
            builder.add_method(
                sel!(webView:didStartProvisionalNavigation:),
                changed as extern "C" fn(_, _, _, _),
            );
            builder.add_method(
                sel!(webView:didFinishNavigation:),
                changed as extern "C" fn(_, _, _, _),
            );
            builder.add_method(
                sel!(webView:didCommitNavigation:),
                changed as extern "C" fn(_, _, _, _),
            );
            builder.add_method(
                sel!(webView:didFailNavigation:withError:),
                failed as extern "C" fn(_, _, _, _, _),
            );
            builder.add_method(
                sel!(webView:didFailProvisionalNavigation:withError:),
                failed as extern "C" fn(_, _, _, _, _),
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
