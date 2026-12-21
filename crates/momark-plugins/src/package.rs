//! 插件包 `.mmplugin`：zip 压缩包，根下就是插件目录的内容（清单、资源、wasm、签名）。
//!
//! 解包时逐条检查路径：不允许绝对路径、`..`、反斜杠和符号链接，单包总大小与文件数有上限，
//! 防止恶意包写到插件目录之外或撑爆磁盘。

use std::fs;
use std::path::{Component, Path, PathBuf};

use momark_preview::zip::Archive;

/// 插件包扩展名。
pub const PACKAGE_EXT: &str = "mmplugin";
/// 解包后总大小上限（与 Momark 扩展包上限一致：20 MiB）。
pub const MAX_TOTAL: usize = 20 * 1024 * 1024;
/// 文件数上限。
pub const MAX_FILES: usize = 2000;

/// 把目录打成 `.mmplugin` 字节。
///
/// # Errors
///
/// 读目录失败、遇到符号链接或超过上限时返回错误。
pub fn pack_dir(root: &Path) -> Result<Vec<u8>, String> {
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    walk(root, root, &mut files)?;
    files.sort_by(|a, b| a.0.cmp(&b.0));
    let total: usize = files.iter().map(|f| f.1.len()).sum();
    if total > MAX_TOTAL || files.len() > MAX_FILES {
        return Err(format!(
            "插件包过大：{} 个文件，共 {total} 字节",
            files.len()
        ));
    }
    let refs: Vec<(&str, &[u8])> = files
        .iter()
        .map(|(n, b)| (n.as_str(), b.as_slice()))
        .collect();
    Ok(build(&refs, true))
}

fn walk(root: &Path, dir: &Path, out: &mut Vec<(String, Vec<u8>)>) -> Result<(), String> {
    for entry in fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))? {
        let path = entry.map_err(|e| e.to_string())?.path();
        let meta = fs::symlink_metadata(&path).map_err(|e| e.to_string())?;
        if meta.file_type().is_symlink() {
            return Err(format!("{}: 插件包内不允许符号链接", path.display()));
        }
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        if name == ".DS_Store" || name == ".git" {
            continue;
        }
        if meta.is_dir() {
            walk(root, &path, out)?;
        } else {
            let rel = path
                .strip_prefix(root)
                .map_err(|e| e.to_string())?
                .components()
                .map(|c| c.as_os_str().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join("/");
            out.push((rel, fs::read(&path).map_err(|e| e.to_string())?));
        }
    }
    Ok(())
}

/// 检查包内路径是否安全，返回相对路径。
///
/// # Errors
///
/// 路径为空、含反斜杠、是绝对路径或跳出包目录时返回说明。
pub fn safe_relative(name: &str) -> Result<PathBuf, String> {
    if name.is_empty() || name.contains('\\') || name.starts_with('/') {
        return Err(format!("包内路径不合法：{name}"));
    }
    let path = PathBuf::from(name);
    for c in path.components() {
        match c {
            Component::Normal(_) => {}
            _ => return Err(format!("包内路径不合法：{name}")),
        }
    }
    Ok(path)
}

/// 把 `.mmplugin` 字节解到 `dest`（`dest` 必须不存在或为空目录）。
///
/// # Errors
///
/// 包损坏、路径不安全、超过上限或写盘失败时返回错误；出错时清理已写出的内容。
pub fn unpack(bytes: &[u8], dest: &Path) -> Result<(), String> {
    let result = unpack_inner(bytes, dest);
    if result.is_err() {
        let _ = fs::remove_dir_all(dest);
    }
    result
}

fn unpack_inner(bytes: &[u8], dest: &Path) -> Result<(), String> {
    let archive = Archive::open(bytes).map_err(|e| format!("插件包损坏：{e:?}"))?;
    let count = archive.entry_count();
    if count > MAX_FILES {
        return Err(format!("插件包文件过多：{count}"));
    }
    fs::create_dir_all(dest).map_err(|e| e.to_string())?;
    let mut total = 0usize;
    for i in 0..count {
        let Some(name) = archive.entry_name(i) else {
            continue;
        };
        if name.ends_with('/') {
            continue;
        }
        let rel = safe_relative(name)?;
        let data = archive
            .read(name)
            .ok_or_else(|| format!("读不到包内文件：{name}"))?
            .map_err(|e| format!("解压 {name} 失败：{e:?}"))?;
        total += data.len();
        if total > MAX_TOTAL {
            return Err("插件包解压后过大".to_owned());
        }
        let path = dest.join(rel);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        fs::write(&path, data).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// 标准 CRC-32（IEEE 802.3，zip 使用的那个）。
fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        crc ^= u32::from(b);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

/// 把 `files`（包内路径、内容）写成标准 zip（deflate，带正确的 CRC，`unzip` 等工具可直接解开）。
pub fn build(files: &[(&str, &[u8])], deflate: bool) -> Vec<u8> {
    let mut out = Vec::new();
    let mut central = Vec::new();
    for (name, content) in files {
        let data = if deflate {
            miniz_oxide::deflate::compress_to_vec(content, 6)
        } else {
            content.to_vec()
        };
        let method: u16 = if deflate { 8 } else { 0 };
        let crc = crc32(content);
        let offset = out.len() as u32;
        // 本地文件头：签名、版本 20、标志 0（UTF-8 名用 0x0800）、方法、时间日期 0、CRC、大小。
        out.extend(0x0403_4b50u32.to_le_bytes());
        out.extend(20u16.to_le_bytes());
        out.extend(0x0800u16.to_le_bytes());
        out.extend(method.to_le_bytes());
        out.extend([0u8; 4]);
        out.extend(crc.to_le_bytes());
        out.extend((data.len() as u32).to_le_bytes());
        out.extend((content.len() as u32).to_le_bytes());
        out.extend((name.len() as u16).to_le_bytes());
        out.extend(0u16.to_le_bytes());
        out.extend(name.as_bytes());
        out.extend(&data);

        central.extend(0x0201_4b50u32.to_le_bytes());
        central.extend(20u16.to_le_bytes());
        central.extend(20u16.to_le_bytes());
        central.extend(0x0800u16.to_le_bytes());
        central.extend(method.to_le_bytes());
        central.extend([0u8; 4]);
        central.extend(crc.to_le_bytes());
        central.extend((data.len() as u32).to_le_bytes());
        central.extend((content.len() as u32).to_le_bytes());
        central.extend((name.len() as u16).to_le_bytes());
        central.extend([0u8; 12]);
        central.extend(offset.to_le_bytes());
        central.extend(name.as_bytes());
    }
    let start = out.len() as u32;
    out.extend(&central);
    out.extend(0x0605_4b50u32.to_le_bytes());
    out.extend([0u8; 4]);
    out.extend((files.len() as u16).to_le_bytes());
    out.extend((files.len() as u16).to_le_bytes());
    out.extend((central.len() as u32).to_le_bytes());
    out.extend(start.to_le_bytes());
    out.extend([0u8; 2]);
    out
}
