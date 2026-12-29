//! Only the two private targets move. Public links are create-only.
use std::{fs, io, os::unix::fs::symlink, path::Path};

#[cfg(target_os = "macos")]
mod doubao;

fn link(target: &Path, dest: &Path) -> io::Result<()> {
    if fs::read_link(dest).as_deref().ok() == Some(target) {
        return Ok(());
    }
    fs::create_dir_all(dest.parent().unwrap())?;
    symlink(target, dest)
}

fn managed(target: &Path, dest: &Path) -> io::Result<()> {
    let record = dest.with_extension("target");
    if record.is_symlink()
        || fs::symlink_metadata(&record).is_ok_and(|m| !m.is_file() || m.len() > 4096)
    {
        return Err(io::ErrorKind::AlreadyExists.into());
    }
    let previous = fs::read(&record);
    if let Ok(old) = fs::read_link(dest) {
        if previous.as_deref().ok() != Some(old.as_os_str().as_encoded_bytes()) {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
        if old == target {
            return Ok(());
        }
        let temp = dest.with_extension("next");
        symlink(target, &temp)?;
        fs::rename(temp, dest)?;
    } else {
        if fs::symlink_metadata(&record).is_ok() {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
        link(target, dest)?;
    }
    use std::io::Write;
    let temp = dest.with_extension("record");
    fs::File::create_new(&temp)?.write_all(target.as_os_str().as_encoded_bytes())?;
    fs::rename(temp, record)
}

// Global paths: https://github.com/vercel-labs/skills/blob/main/docs/agents.md
// Detect clients individually, but create only one link for shared readers.
fn installed_agents(
    home: &Path,
    env: impl Fn(&str) -> Option<std::path::PathBuf>,
) -> Vec<std::path::PathBuf> {
    let base = |key, default: &str| {
        env(key)
            .filter(|p| p.is_absolute())
            .unwrap_or_else(|| home.join(default))
    };
    let config = base("XDG_CONFIG_HOME", ".config");
    let mut agents: Vec<_> = [
        ".adal",
        ".aider-desk",
        ".astrbot/data",
        ".bob",
        ".codeartsdoer",
        ".codebuddy",
        ".codemaker",
        ".continue",
        ".inferencesh",
        ".kode",
        ".lingma",
        ".moxby",
        ".neovate",
        ".ona",
        ".qoder",
        ".qoder-cn",
        ".qoderwork",
        ".qwenworkcn",
        ".workbuddy",
        ".snowflake/cortex",
        ".terramind",
        ".tinycloud",
        ".trae",
        ".trae-cn",
    ]
    .iter()
    .map(|dir| home.join(dir))
    .chain([
        base("CLAUDE_CONFIG_DIR", ".claude"),
        base("HERMES_HOME", ".hermes"),
        env("OPENCLAW_STATE_DIR")
            .filter(|p| p.is_absolute())
            .unwrap_or_else(|| base("OPENCLAW_HOME", "").join(".openclaw")),
    ])
    .filter(|dir| dir.is_dir())
    .collect();
    let shared = [
        ".agents",
        ".augment",
        ".cline",
        ".codeium/windsurf",
        ".codestudio",
        ".commandcode",
        ".copilot",
        ".cursor",
        ".deepagents",
        ".dexto",
        ".factory",
        ".firebender",
        ".forge",
        ".fx",
        ".gemini",
        ".jazz",
        ".junie",
        ".kilo",
        ".kilocode",
        ".kimi-code",
        ".kimi",
        ".kiro",
        ".loaf",
        ".mcpjam",
        ".minimax",
        ".mux",
        ".openhands",
        ".pi/agent",
        ".pochi",
        ".posit/assistant",
        ".roo",
        ".rovo",
        ".rovodev",
        ".tabnine",
        ".warp",
        ".zcode",
        ".zencoder",
    ]
    .iter()
    .any(|dir| home.join(dir).is_dir())
        || [
            "amp", "crush", "devin", "goose", "kimchi", "opencode", "zed",
        ]
        .iter()
        .any(|dir| config.join(dir).is_dir())
        || [
            ("CODEX_HOME", ".codex"),
            ("AUTOHAND_HOME", ".autohand"),
            ("GROK_HOME", ".grok"),
            ("QWEN_HOME", ".qwen"),
            ("VIBE_HOME", ".vibe"),
            ("REASONIX_HOME", ".reasonix"),
            ("SARVAM_HOME", ".sarvam"),
        ]
        .iter()
        .any(|(key, dir)| base(key, dir).is_dir());
    if shared {
        agents.push(home.join(".agents"));
    }
    if [
        "antigravity",
        "antigravity-ide",
        "config/skills",
        "config/config.json",
    ]
    .iter()
    .any(|path| home.join(".gemini").join(path).exists())
    {
        agents.push(home.join(".gemini/config"));
    }
    if config.join("agents").join("skills").is_dir() {
        agents.push(config.join("agents"));
    }
    agents
}

fn sync(
    home: &Path,
    cli: &Path,
    skill: &Path,
    env: impl Fn(&str) -> Option<std::path::PathBuf>,
) -> io::Result<()> {
    let root = home.join(".local/share/momark/agent");
    if root.is_symlink() {
        return Err(io::ErrorKind::AlreadyExists.into());
    }
    fs::create_dir_all(&root)?;
    let bin = root.join("momark-cli");
    let guide = root.join("momark");
    let cli_result =
        managed(cli, &bin).and_then(|()| link(&bin, &home.join(".local/bin/momark-cli")));
    if skill.join("SKILL.md").is_file() && managed(skill, &guide).is_ok() {
        #[cfg(target_os = "macos")]
        for dir in doubao::skill_dirs(home) {
            let _ = link(&guide, &dir.join("momark"));
        }
        for dir in installed_agents(home, env) {
            let _ = link(&guide, &dir.join("skills/momark"));
        }
    }
    cli_result
}

pub(super) fn install(cli: &Path, link: &Path) -> io::Result<()> {
    let home = link.ancestors().nth(3).ok_or(io::ErrorKind::InvalidInput)?;
    let skill = skill_path(cli).ok_or(io::ErrorKind::InvalidInput)?;
    sync(home, cli, &skill, |key| {
        std::env::var_os(key).map(Into::into)
    })
}

pub(super) fn skill_path(cli: &Path) -> Option<std::path::PathBuf> {
    Some(cli.ancestors().nth(2)?.join(if cfg!(target_os = "macos") {
        "Resources/skills/momark"
    } else {
        "share/momark/skills/momark"
    }))
}

#[test]
fn sync_protects_unmanaged_entries() {
    let home = std::env::temp_dir().join(format!("momark-agent-{}", std::process::id()));
    fs::create_dir(&home).unwrap();
    let skill = home.join("bundle");
    fs::create_dir(&skill).unwrap();
    fs::write(skill.join("SKILL.md"), "guide").unwrap();
    assert!(installed_agents(&home, |_| None).is_empty());
    for dir in [
        ".cursor",
        ".gemini",
        ".codeium/windsurf",
        ".config/opencode",
        ".config/amp",
        ".gemini/antigravity-ide",
        ".trae-cn",
        ".openclaw",
        ".continue",
        ".kimi",
    ] {
        fs::create_dir_all(home.join(dir)).unwrap();
    }
    let owned = home.join(".agents/skills/momark");
    let foreign = home.join(".claude/skills/momark");
    // Codex may be installed before the first shared skill creates ~/.agents.
    fs::create_dir(home.join(".codex")).unwrap();
    fs::create_dir_all(foreign.parent().unwrap()).unwrap();
    symlink("custom", &foreign).unwrap();
    let bin = home.join(".local/bin/momark-cli");
    for version in ["v1", "v1", "v2"] {
        let cli = home.join(version);
        fs::write(&cli, version).unwrap();
        sync(&home, &cli, &skill, |_| None).unwrap();
        for dir in [
            ".agents",
            ".gemini/config",
            ".trae-cn",
            ".openclaw",
            ".continue",
        ] {
            assert_eq!(
                fs::read_to_string(home.join(dir).join("skills/momark/SKILL.md")).unwrap(),
                "guide"
            );
        }
        assert!(!home.join(".copilot").exists());
        assert_eq!(fs::read_to_string(&bin).unwrap(), version);
        assert_eq!(
            fs::canonicalize(&owned).unwrap(),
            fs::canonicalize(&skill).unwrap()
        );
        assert_eq!(fs::read_link(&foreign).unwrap(), Path::new("custom"));
    }
    fs::remove_file(&bin).unwrap();
    fs::write(&bin, "custom").unwrap();
    assert!(sync(&home, &home.join("v1"), &skill, |_| None).is_err());
    assert_eq!(fs::read_to_string(&bin).unwrap(), "custom");
    let private = home.join(".local/share/momark/agent/momark");
    fs::remove_file(&private).unwrap();
    symlink("not-managed", &private).unwrap();
    assert!(managed(&skill, &private).is_err());
    assert_eq!(fs::read_link(private).unwrap(), Path::new("not-managed"));
    fs::remove_dir_all(home).unwrap();
}

#[test]
fn shared_skill_discovery_does_not_depend_on_codex() {
    let home = std::env::temp_dir().join(format!("momark-shared-{}", std::process::id()));
    fs::create_dir(&home).unwrap();
    for marker in [
        ".cursor",
        ".config/opencode",
        ".copilot",
        ".gemini",
        ".codeium/windsurf",
        ".cline",
        ".kimi",
        ".qwen",
        ".codex",
        ".config/zed",
    ] {
        let dir = home.join(marker);
        fs::create_dir_all(&dir).unwrap();
        assert_eq!(
            installed_agents(&home, |_| None),
            [home.join(".agents")],
            "{marker}"
        );
        fs::remove_dir(dir).unwrap();
    }
    let custom = home.join("custom");
    fs::create_dir(&custom).unwrap();
    assert_eq!(
        installed_agents(&home, |key| (key == "CLAUDE_CONFIG_DIR")
            .then(|| custom.clone())),
        [custom]
    );
    fs::remove_dir_all(home).unwrap();
}

#[test]
fn office_agents_use_their_own_skill_dirs_and_refresh_on_upgrade() {
    let home = std::env::temp_dir().join(format!("momark-office-{}", std::process::id()));
    fs::create_dir(&home).unwrap();
    let mut stores: Vec<_> = [
        ".workbuddy",
        ".qoder",
        ".qoder-cn",
        ".qoderwork",
        ".qwenworkcn",
    ]
    .iter()
    .map(|client| home.join(client).join("skills"))
    .collect();
    #[cfg(target_os = "macos")]
    for profile in ["Doubao/Default/.doubao", "DoubaoWork/Profile 2/.doubaowork"] {
        stores.push(
            home.join("Library/Application Support")
                .join(profile)
                .join("agent_mode/workspace/.user_skills"),
        );
    }
    for dir in &stores {
        fs::create_dir_all(dir).unwrap();
    }
    let builtin = home
        .join("Library/Application Support/Doubao/Default/.doubao/agent_mode/workspace/.skills");
    fs::create_dir_all(&builtin).unwrap();
    for version in ["v1", "v2"] {
        let guide = home.join(version);
        fs::create_dir(&guide).unwrap();
        fs::write(guide.join("SKILL.md"), version).unwrap();
        sync(&home, &guide.join("cli"), &guide, |_| None).unwrap();
        for dir in &stores {
            assert_eq!(
                fs::read_to_string(dir.join("momark/SKILL.md")).unwrap(),
                version
            );
        }
        assert!(!builtin.join("momark").exists());
        assert!(!home.join(".qwen").exists());
    }
    fs::remove_dir_all(home).unwrap();
}
