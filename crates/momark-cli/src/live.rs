//! Workspace-confined preview and live context. The socket never accepts edits.
use crate::commands::{CliError, GlobalOpts, Result};
use crate::workspace_fs::{read_regular_utf8, resolve_workspace_file};
use momark_config::WorkspaceLayout;
use momark_core::attribution::AttributionMap;
use serde_json::{Value, json};
use std::path::Path;

pub fn run(opts: &GlobalOpts, cmd: &str, args: &[String]) -> Result<String> {
    let [file] = args else {
        return Err(CliError::usage(format!("{cmd} <FILE>")));
    };
    let (name, path) = resolve_workspace_file(&WorkspaceLayout::new(&opts.workspace), file)?;
    if !momark_preview::markdown::is_markdown(&path) {
        return Err(CliError::usage("需要 Markdown 文件"));
    }
    let disk = read_regular_utf8(&path, &name)?;
    let path = momark_config::files::canonicalize(path).map_err(CliError::io)?;
    if cmd == "preview" {
        if momark_config::Config::load().0.experimental_agent == Some(false) {
            return Err(CliError::usage("Agent 已关闭"));
        }
        // macOS may return the launcher symlink instead of the bundled CLI.
        let cli = std::env::current_exe().map_err(CliError::io)?;
        let exe = momark_config::files::canonicalize(cli)
            .map_err(CliError::io)?
            .with_file_name(if cfg!(windows) {
                "momark.exe"
            } else {
                "momark"
            });
        use std::process::{Command, Stdio};
        Command::new(exe)
            .arg(&path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(CliError::io)?;
        return Ok(format!("{}\n", json!({"requested":path})));
    }
    Ok(format!("{}\n", context(&path, &disk)?))
}

#[cfg(unix)]
fn fetch(path: &Path) -> std::io::Result<Value> {
    use momark_config::instance::private_file;
    let addr = private_file("app", "sock", cfg!(test))
        .ok_or_else(|| std::io::Error::other("无本地通道"))?;
    exchange(std::os::unix::net::UnixStream::connect(addr)?, path)
}

#[cfg(unix)]
fn exchange(mut stream: std::os::unix::net::UnixStream, path: &Path) -> std::io::Result<Value> {
    use momark_config::instance::CONTEXT;
    use std::io::{Read, Write};
    let timeout = Some(std::time::Duration::from_secs(3));
    stream.set_read_timeout(timeout)?;
    stream.set_write_timeout(timeout)?;
    stream.write_all(CONTEXT)?;
    stream.write_all(path.as_os_str().as_encoded_bytes())?;
    stream.shutdown(std::net::Shutdown::Write)?;
    let mut buf = Vec::new();
    stream.take(4 * 1024 * 1024 + 1).read_to_end(&mut buf)?;
    if buf.len() > 4 * 1024 * 1024 {
        return Err(std::io::Error::other("上下文过大"));
    }
    Ok(serde_json::from_slice(&buf)?)
}
#[cfg(not(unix))]
fn fetch(_: &Path) -> std::io::Result<Value> {
    Err(std::io::Error::other("当前平台不支持实时选区"))
}

pub fn context(path: &Path, disk: &str) -> Result<Value> {
    let path = momark_config::files::canonicalize(path).map_err(CliError::io)?;
    let value = fetch(&path).map_err(|_| {
        CliError::conflict(
            "无法读取实时上下文，请确认墨记已启用 Agent，且目标文档已保存并唯一打开在活动标签",
        )
    })?;
    validate(&path, disk, value)
}

fn validate(path: &Path, disk: &str, mut value: Value) -> Result<Value> {
    let body = disk.strip_prefix('\u{feff}').unwrap_or(disk);
    if path.to_str().is_none()
        || value["path"].as_str() != path.to_str()
        || value["bufferRev"] != AttributionMap::fingerprint(body)
        || value.get("selection").is_none()
        || value.get("annotations").is_none()
    {
        return Err(CliError::conflict("文档路径或内容不匹配"));
    }
    value["rev"] = json!(AttributionMap::fingerprint(disk));
    value["context"] = json!(AttributionMap::fingerprint(&value.to_string()));
    Ok(value)
}

#[cfg(unix)]
#[test]
fn live_context_binds_document_content_and_notes() {
    use std::io::{Read, Write};
    let path = Path::new("/中文.md");
    let (client, mut app) = std::os::unix::net::UnixStream::pair().unwrap();
    let worker = std::thread::spawn(move || {
        let mut bytes = String::new();
        app.read_to_string(&mut bytes).unwrap();
        assert_eq!(bytes, "momark-context 1\n/中文.md");
        write!(app,"{}",json!({"path":path,"bufferRev":AttributionMap::fingerprint("abc"),"selection":null,"annotations":[]})).unwrap();
    });
    let mut reply = exchange(client, path).unwrap();
    worker.join().unwrap();
    assert!(validate(path, "def", reply.clone()).is_err());
    assert!(validate(Path::new("/other.md"), "abc", reply.clone()).is_err());
    let first = validate(path, "abc", reply.clone()).unwrap();
    reply["annotations"] = json!(["改写"]);
    let second = validate(path, "abc", reply.clone()).unwrap();
    assert_ne!(first["context"], second["context"]);
    reply["selection"] = json!({"text":"a"});
    assert_ne!(
        second["context"],
        validate(path, "abc", reply).unwrap()["context"]
    );
}
