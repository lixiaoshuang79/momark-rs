//! Local instance paths shared by the desktop and CLI.
#![allow(clippy::disallowed_methods)]
use std::path::{Path, PathBuf};

/// Read-only context request, followed by the canonical UTF-8 file name.
pub const CONTEXT: &[u8] = b"momark-context 1\n";

/// 返回当前用户私有目录中名为 `momark-{name}.{extension}` 的文件路径。
///
/// 路径长度超出系统对套接字路径的限制时返回 `None`。
pub fn private_file(name: &str, extension: &str, testing: bool) -> Option<PathBuf> {
    // 限制取下限：macOS 的套接字路径最多 104 字节（含结尾的 NUL），Linux 为 108 字节，
    // 这里按 104 字节减去结尾 NUL 占用的 1 字节，路径本身不得超过 103 字节。
    const LIMIT: usize = 103;
    // macOS 的 `$TMPDIR` 每个用户各有一个，其他用户无法进入；Linux 使用 `$XDG_RUNTIME_DIR`。
    // 两者都可能被环境变量指到其他用户可写的目录，因此同样检查归属与权限，不合格时改用
    // 状态文件所在的目录。
    let runtime = if cfg!(target_os = "macos") {
        Some(std::env::temp_dir())
    } else {
        std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from)
    };
    let dir = runtime.filter(|dir| private_dir(dir)).or_else(|| {
        // 状态文件所在的目录在第一次启动时可能不存在，需要先以 0700 权限创建，否则无法
        // 获取锁文件，也无法创建套接字。
        let dir = crate::state_path()?.parent()?.to_path_buf();
        create_private_dir(&dir);
        private_dir(&dir).then_some(dir)
    })?;
    // 测试使用另一套名字，避免把目标交给本机正在运行的 momark 并使其切换到前台。
    let prefix = if testing { "momark-test" } else { "momark" };
    let path = dir.join(format!("{prefix}-{name}.{extension}"));
    (path.as_os_str().len() <= LIMIT).then_some(path)
}

/// 是否只有当前用户能访问目录 `dir`：属主与主目录相同，且其他用户没有任何权限。
///
/// `$XDG_RUNTIME_DIR` 的规范要求权限为 0700。环境变量指向其他位置或目录权限被放宽时，
/// 该目录不被采用。
#[cfg(unix)]
pub fn private_dir(dir: &Path) -> bool {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    let (Ok(metadata), Some(home)) = (std::fs::metadata(dir), std::env::var_os("HOME")) else {
        return false;
    };
    let Ok(home) = std::fs::metadata(home) else {
        return false;
    };
    metadata.is_dir() && metadata.uid() == home.uid() && metadata.permissions().mode() & 0o077 == 0
}

/// 创建目录 `dir` 及其上级目录，新建目录的权限为 0700。
///
/// 创建失败时不报告错误，由后续使用该目录的操作失败。
fn create_private_dir(dir: &Path) {
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    let _ = builder.create(dir);
}

/// 是否只有当前用户能访问目录 `dir`；不支持 Unix 权限的系统上只检查目录是否存在。
#[cfg(not(unix))]
pub fn private_dir(dir: &Path) -> bool {
    dir.is_dir()
}
