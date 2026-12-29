//! macOS 上 `winit` 没有提供、需要直接调用 `AppKit` 的能力。
//!
//! 包括窗口背后的 `NSWindow`、菜单（含「窗口」菜单和程序坞菜单）、文件对话框、目录菜单、拖出
//! 文件和帧同步（`CADisplayLink`）。所有 Objective-C 消息发送都集中在本模块；除特别说明外，函数
//! 只能在主线程调用，各处的线程前提由紧贴 `unsafe` 块的 `// SAFETY:` 注释说明。

// 范围：本模块及其全部子模块；每个 `unsafe` 块都有 `// SAFETY:` 说明。
#![allow(unsafe_code)] // Objective-C 消息发送和运行时

mod app_menu;
mod default_app;
mod desktop_menu;
mod dialogs;
mod display_link;
// 测试中以 `TreeState::dragged_out` 代替系统的拖放。
pub(crate) mod browser;
#[cfg_attr(test, allow(dead_code))]
mod drag;
mod files;
mod folder_menu;
mod icloud;
pub mod install;
mod mouse;
mod pasteboard;
mod recent_documents;
mod text_input;
mod updates;
pub(crate) mod webview;
mod window;
mod window_menu;

pub use app_menu::{
    add_settings_menu, intercept_quit, on_menu_command, on_open_files, on_reopen,
    suspend_menu_shortcuts,
};
pub use default_app::DefaultMarkdownStatus;
#[cfg_attr(test, allow(unused_imports))]
pub use default_app::{default_markdown_status, set_default_markdown_app};
pub(crate) use desktop_menu::{
    add_native_update_item, install as install_desktop_menu, refresh as refresh_desktop_menu,
};
pub(crate) use dialogs::application_icon_pixels;
pub use dialogs::{
    AlertButton, MOD_COMMAND, MenuIcon, MenuItem, MenuPlace, Panel, alert, key_equivalent,
    popup_menu, show_panel,
};
pub use display_link::DisplayLink;
#[cfg_attr(test, allow(unused_imports))]
pub use drag::drag_files;
pub use drag::dragging_out;
pub(crate) use files::application_path;
pub use files::{default_browser, move_to_trash};
pub use folder_menu::{FolderItem, on_folder_menu, popup_folder_menu};
#[cfg_attr(test, allow(unused_imports))]
pub(crate) use icloud::ubiquity_documents_dir;
pub(crate) use icloud::{icloud_file_status, is_icloud_item};
pub use mouse::{capture_left_click_count, take_left_click_count};
// 测试中由 `App` 上的字段代替剪贴板，不使用这两个函数。
#[cfg(not(test))]
pub use pasteboard::{pasteboard_editor_data, set_pasteboard_png};
#[cfg_attr(test, allow(unused_imports))]
pub use pasteboard::{pasteboard_has_image, pasteboard_png, pasteboard_source};
pub use recent_documents::sync_recent_documents;
pub use text_input::{capture_inserted_text, with_inserted_text};
pub use updates::start as start_updates;

/// 检查更新：Sparkle 启用时交给它（由它显示更新窗口），否则用内置的发布检查查询 GitHub
/// Releases，结果写进各窗口共用的 `UpdateState`。
pub fn check_for_updates(user: bool) {
    if updates::available() {
        updates::check(user);
    } else {
        crate::release_updates::check(user);
    }
}

/// 切换更新通道：只作用于 Sparkle；内置的发布检查始终取最新发布的版本。
pub fn set_update_channel(channel: momark_config::UpdateChannel) {
    updates::set_channel(channel);
}

/// Sparkle 是否启用：决定点状态栏的更新按钮时交给 Sparkle 还是打开发布页。
pub fn sparkle_available() -> bool {
    updates::available()
}
pub use window::hide_titlebar_separator;
pub use window::{
    TrafficLights, has_sheet, keep_title_bar_drags, make_invisible, mouse_location,
    preferred_language, reduce_motion, show_without_focus, title_bar_double_click, under_cursor,
};
pub use window_menu::add_window_menus;

use std::ffi::{CStr, CString, OsStr, c_char};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use block2::RcBlock;
use momark_render::Image;
use objc2::ffi;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, Imp, Sel};
use objc2::{class, msg_send, sel};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winit::window::Window;

/// 返回 `winit` 窗口的内容视图（`NSView`），不是 `AppKit` 窗口时返回 `None`。
fn ns_view(window: &Window) -> Option<&AnyObject> {
    let handle = window.window_handle().ok()?;
    let RawWindowHandle::AppKit(handle) = handle.as_raw() else {
        return None;
    };

    // SAFETY: 句柄来自仍然存活的 winit 窗口，`ns_view` 指向有效的 NSView；调用方在主线程上调用，
    // 满足 AppKit 的线程要求。返回引用的生命周期与 `window` 相同，winit 窗口存活期间其 NSView
    // 保持有效。
    Some(unsafe { handle.ns_view.cast().as_ref() })
}

/// 返回 `winit` 窗口背后的 `NSWindow`，不是 `AppKit` 窗口时返回 `None`。
fn ns_window(window: &Window) -> Option<&AnyObject> {
    let view = ns_view(window)?;
    // SAFETY: `view` 是主线程上有效的 NSView，`window` 是其公开属性，可能为空，先判空再使用。
    // winit 窗口存活期间其 NSWindow 保持有效，返回引用的生命周期与 `window` 相同。
    unsafe {
        let ns_window: *mut AnyObject = msg_send![view, window];
        ns_window.as_ref()
    }
}

/// 为 `class` 添加实例方法 `sel`，实现为 `imp`、类型编码为 `types`，返回是否添加成功。
///
/// `class` 自身已有该方法时不修改类并返回 `false`，不替换已有的实现。
///
/// # Safety
///
/// `imp` 必须是由 `extern "C-unwind" fn` 转换来的函数指针，其签名与 `types` 描述的返回值和参数
/// 类型一致；`Imp` 是不带参数类型的函数指针，运行时按该编码传参。
unsafe fn add_raw_method(class: &AnyClass, sel: Sel, imp: Imp, types: &CStr) -> bool {
    let class = (class as *const AnyClass).cast_mut();
    // SAFETY: `class` 是有效的类对象，`types` 是以 NUL 结尾的 C 字符串，借用保证它在调用期间有效；
    // `imp` 的签名由调用方保证与编码一致。
    unsafe { ffi::class_addMethod(class, sel, imp, types.as_ptr()).as_bool() }
}

// Main thread only. A native Open/Save sheet can steal focus from every
// editor window while the user is still interacting with the application.
pub(crate) fn background_without_sheets() -> bool {
    use objc2::{
        class, msg_send,
        runtime::{AnyObject, Bool},
    };
    // SAFETY: All objects are owned by AppKit for this synchronous query.
    unsafe {
        let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
        let active: Bool = msg_send![app, isActive];
        let modal: *mut AnyObject = msg_send![app, modalWindow];
        if active.as_bool() || !modal.is_null() {
            return false;
        }
        let windows: *mut AnyObject = msg_send![app, windows];
        let count: usize = msg_send![windows, count];
        (0..count).all(|i| {
            let w: *mut AnyObject = msg_send![windows, objectAtIndex: i];
            let sheet: *mut AnyObject = msg_send![w, attachedSheet];
            sheet.is_null()
        })
    }
}

#[cfg(test)]
mod tests;
