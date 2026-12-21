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
    _delegate: Retained<AnyObject>,
    shown: bool,
}

impl Drop for View {
    fn drop(&mut self) {
        // SAFETY: 主线程；先停止加载再移出视图层级。
        unsafe {
            let _: () = msg_send![&*self.web, stopLoading];
            let _: () = msg_send![&*self.web, removeFromSuperview];
        }
    }
}

thread_local! {
    static VIEWS: RefCell<HashMap<u64, View>> = RefCell::new(HashMap::new());
}

/// 按本帧的页签与内容区摆放网页视图，执行待办指令并读回状态。`content` 为 `None`（面板收起、
/// 切到别的档或插件关闭）时全部隐藏；页签被关掉的网页视图销毁。
pub(crate) fn sync(window: &Window, pages: &mut [WebPage], active: usize, content: Option<Rect>) {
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
            // SAFETY: 主线程；网页视图由本模块持有。
            unsafe {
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
                    }
                    _ => {
                        if view.shown {
                            let _: () = msg_send![&*view.web, setHidden: true];
                            view.shown = false;
                        }
                    }
                }
            }
        }
    });
}

/// 销毁全部网页视图（插件关闭时）。
pub(crate) fn clear() {
    VIEWS.with_borrow_mut(HashMap::clear);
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
        Some(View {
            web,
            _delegate: delegate,
            shown: true,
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
