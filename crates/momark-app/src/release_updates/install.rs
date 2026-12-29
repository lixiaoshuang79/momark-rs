//! The trust anchor is the official GitHub API over HTTPS. An ad-hoc
//! signature checks bundle integrity, not publisher identity.
use super::{AtomicBool, Mutex, Ordering, REPOSITORY};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{self, Read},
    os::unix::fs::{OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};
use tempfile::TempDir;

const APP: &str = "墨记.app";
const MAX: u64 = 128 * 1024 * 1024;
static PRIMARY: AtomicBool = AtomicBool::new(false);
static READY: Mutex<Option<Pending>> = Mutex::new(None);
struct Pending {
    dir: TempDir,
    app: PathBuf,
    old: String,
    new: String,
}
pub(crate) fn enable() {
    PRIMARY.store(true, Ordering::Release);
}

pub(super) fn curl() -> Command {
    let mut c = Command::new("/usr/bin/curl");
    c.args([
        "-q",
        "--proto",
        "=https",
        "--proxy-anyauth",
        "--connect-timeout",
        "10",
    ]);
    momark_editor::proxy::apply(&mut c);
    c
}

struct Asset {
    url: String,
    size: u64,
    digest: String,
}
fn asset(json: &str, version: &str, current: &str) -> Option<Asset> {
    let core = version.strip_suffix("-Alpha").unwrap_or(version);
    if !super::is_semver(core)
        || core.contains('-')
        || !momark_config::compare_versions(version, current).is_gt()
    {
        return None;
    }
    let releases: Value = serde_json::from_str(json).ok()?;
    let tag = format!("v{version}");
    let mut matches = releases.as_array()?.iter().filter(|r| r["tag_name"] == tag);
    let r = matches.next()?;
    if matches.next().is_some() || r["draft"] != false || r["prerelease"] != (core != version) {
        return None;
    }
    let name = format!("MoMark-{version}-arm64.zip");
    let mut assets = r["assets"].as_array()?.iter().filter(|a| a["name"] == name);
    let a = assets.next()?;
    let url = format!("https://github.com/{REPOSITORY}/releases/download/{tag}/{name}");
    let size = a["size"].as_u64()?;
    let digest = a["digest"].as_str()?.strip_prefix("sha256:")?;
    if assets.next().is_some()
        || a["state"] != "uploaded"
        || a["browser_download_url"] != url
        || !(1..=MAX).contains(&size)
        || digest.len() != 64
        || !digest.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return None;
    }
    Some(Asset {
        url,
        size,
        digest: digest.to_ascii_lowercase(),
    })
}

fn require(ok: bool) -> io::Result<()> {
    if ok {
        Ok(())
    } else {
        Err(io::ErrorKind::InvalidData.into())
    }
}

fn download(a: &Asset, path: &Path) -> io::Result<()> {
    // Follow only GitHub's signed asset redirect, never an arbitrary Location.
    let mut url = a.url.clone();
    for step in 0..2 {
        let out = curl()
            .args([
                "-fsS",
                "--max-time",
                "120",
                "--max-filesize",
                &a.size.to_string(),
                "-w",
                "%{http_code} %{redirect_url}",
                "-o",
            ])
            .arg(path)
            .arg("--")
            .arg(&url)
            .output()?;
        require(out.status.success())?;
        let status = String::from_utf8_lossy(&out.stdout);
        if status == "200 " {
            return verify_zip(a, path);
        }
        let Some(next) = status.strip_prefix("302 ") else {
            break;
        };
        require(
            step == 0
                && next.starts_with("https://release-assets.githubusercontent.com/")
                && !next.contains(['\r', '\n', '\\']),
        )?;
        url = next.to_owned();
    }
    Err(io::ErrorKind::InvalidData.into())
}
fn verify_zip(a: &Asset, path: &Path) -> io::Result<()> {
    require(fs::metadata(path)?.len() == a.size)?;
    let mut hash = Sha256::new();
    io::copy(&mut fs::File::open(path)?, &mut hash)?;
    require(format!("{:x}", hash.finalize()) == a.digest)
}

fn tar() -> Command {
    let mut c = Command::new("/usr/bin/tar");
    c.env_clear().env("LC_ALL", "en_US.UTF-8");
    c
}

// bsdtar never writes into the filesystem. Only copy bounded stdout into
// new files in a private directory; reject links, glob patterns and aliases.
fn extract(zip: &Path, dir: &Path) -> io::Result<()> {
    let mut magic = [0; 4];
    fs::File::open(zip)?.read_exact(&mut magic)?;
    require(magic == *b"PK\x03\x04")?;
    let mut list = tar().arg("-tvf").arg(zip).stdout(Stdio::piped()).spawn()?;
    let mut bytes = Vec::new();
    list.stdout
        .take()
        .unwrap()
        .take(65537)
        .read_to_end(&mut bytes)?;
    require(list.wait()?.success() && bytes.len() <= 65536)?;
    let listing = std::str::from_utf8(&bytes).map_err(|_| io::ErrorKind::InvalidData)?;
    let mut total = 0;
    for line in listing.lines() {
        let fields: Vec<_> = line.split_whitespace().collect();
        require(fields.len() == 9 && matches!(line.as_bytes().first(), Some(b'd' | b'-')))?;
        let name = fields[8];
        let rel = name
            .strip_prefix("墨记.app/")
            .ok_or(io::ErrorKind::InvalidData)?;
        if rel.is_empty() {
            require(line.starts_with('d'))?;
            continue;
        }
        require(rel.trim_end_matches('/').split('/').all(|s| {
            !matches!(s, "" | "." | "..")
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        }))?;
        if line.starts_with('d') || name.rsplit('/').next().unwrap().starts_with("._") {
            continue;
        }
        let size = fields[4]
            .parse::<u64>()
            .map_err(|_| io::ErrorKind::InvalidData)?;
        require(size <= MAX && total + size <= MAX * 3)?;
        total += size;
        let dest = dir.join(name);
        fs::create_dir_all(dest.parent().unwrap())?;
        let mode = if rel.starts_with("Contents/MacOS/") {
            0o755
        } else {
            0o644
        };
        let mut file = fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .mode(mode)
            .open(dest)?;
        let mut child = tar()
            .args(["--no-mac-metadata", "-xOf"])
            .arg(zip)
            .arg(name)
            .stdout(Stdio::piped())
            .spawn()?;
        let n = io::copy(&mut child.stdout.take().unwrap().take(size + 1), &mut file);
        require(child.wait()?.success() && n? == size)?;
    }
    require(total > 0)
}

fn verify(app: &Path, version: &str) -> io::Result<String> {
    let plist = app.join("Contents/Info.plist");
    for (key, want) in [
        ("CFBundleIdentifier", "com.momark.native"),
        ("CFBundleExecutable", "momark"),
        ("CFBundlePackageType", "APPL"),
        ("CFBundleShortVersionString", version),
        ("CFBundleVersion", version.split(' ').next().unwrap()),
    ] {
        let out = Command::new("/usr/bin/plutil")
            .args(["-extract", key, "raw", "-o", "-"])
            .arg(&plist)
            .output()?;
        require(out.status.success() && out.stdout == format!("{want}\n").as_bytes())?;
    }
    let arch = Command::new("/usr/bin/lipo")
        .arg("-archs")
        .arg(app.join("Contents/MacOS/momark"))
        .output()?;
    require(arch.status.success() && arch.stdout == b"arm64\n")?;
    require(
        Command::new("/usr/bin/codesign")
            .args(["--verify", "--strict", "--deep"])
            .arg(app)
            .output()?
            .status
            .success(),
    )?;
    let out = Command::new("/usr/bin/codesign")
        .args(["-dv", "--verbose=4"])
        .arg(app)
        .output()?;
    let text = String::from_utf8_lossy(&out.stderr);
    require(out.status.success() && text.lines().any(|l| l == "Signature=adhoc"))?;
    let hash = text
        .lines()
        .find_map(|l| l.strip_prefix("CDHash="))
        .ok_or(io::ErrorKind::InvalidData)?;
    require(hash.len() == 40 && hash.bytes().all(|b| b.is_ascii_hexdigit()))?;
    Ok(hash.to_owned())
}

pub(super) fn prepare(json: &str, version: &str) {
    if !cfg!(target_arch = "aarch64")
        || !PRIMARY.load(Ordering::Acquire)
        || READY.lock().unwrap().is_some()
    {
        return;
    }
    let Some(a) = asset(json, version, momark_version::VERSION) else {
        return;
    };
    match stage(&a, version) {
        Ok(p) => {
            let mut ready = READY.lock().unwrap();
            if PRIMARY.load(Ordering::Acquire) {
                *ready = Some(p);
            }
        }
        Err(e) => eprintln!("MoMark update deferred: {e}"),
    }
}
fn stage(a: &Asset, version: &str) -> io::Result<Pending> {
    let exe = std::env::current_exe()?.canonicalize()?;
    let app = exe
        .ancestors()
        .nth(3)
        .ok_or(io::ErrorKind::InvalidData)?
        .to_owned();
    require(
        app.ends_with(APP)
            && exe == app.join("Contents/MacOS/momark")
            && !app.starts_with("/Volumes")
            && !app.to_string_lossy().contains("/AppTranslocation/"),
    )?;
    let old = verify(&app, momark_version::VERSION)?;
    let dir = tempfile::Builder::new()
        .permissions(fs::Permissions::from_mode(0o700))
        .prefix(".momark-update-")
        .tempdir_in(app.parent().unwrap())?;
    let zip = dir.path().join("update.zip");
    download(a, &zip)?;
    extract(&zip, dir.path())?;
    let new = verify(&dir.path().join(APP), &version.replace('-', " "))?;
    fs::remove_file(zip)?;
    Ok(Pending { dir, app, old, new })
}

fn take_ready(
    ready: &mut Option<Pending>,
    on: bool,
    safe: impl FnOnce() -> bool,
) -> Option<Pending> {
    if !on {
        ready.take();
        return None;
    }
    if ready.is_some() && safe() {
        ready.take()
    } else {
        None
    }
}

pub(crate) fn discard() {
    PRIMARY.store(false, Ordering::Release);
    READY.lock().unwrap().take();
}

pub(crate) fn try_restart(on: bool, safe: impl FnOnce() -> bool) -> bool {
    let Some(p) = take_ready(&mut READY.lock().unwrap(), on, || {
        safe() && crate::macos::background_without_sheets()
    }) else {
        return false;
    };
    let child = Command::new("/bin/sh")
        .env_clear()
        .args(["-c", include_str!("replace.sh"), "momark-update"])
        .arg(std::process::id().to_string())
        .arg(&p.app)
        .arg(p.dir.path())
        .arg(p.old)
        .arg(p.new)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    if child.is_err() {
        return false;
    }
    let _ = p.dir.keep();
    true
}

#[cfg(test)]
mod tests;
