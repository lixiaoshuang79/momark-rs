//! 墨记插件管理：官方认证、打包、安装、更新、回退、卸载与插件索引。
//!
//! 设计参照 magpie：内置官方插件、可下载的官方认证插件、第三方插件三类共用一套生命周期；
//! 官方插件默认自动更新，第三方插件的更新需用户确认；权限扩大时暂停，等用户重新授权。
//! 本 crate 不依赖界面，命令行与设置页都调用它。

pub mod cli;
pub mod index;
pub mod manager;
pub mod package;
pub mod signature;
pub mod state;

pub use index::{Index, IndexEntry};
pub use manager::{Builtin, InstallReport, Manager, PluginInfo};
pub use signature::Verification;
pub use state::{AutoUpdate, PluginRecord, Source, State};

#[cfg(test)]
mod tests;
