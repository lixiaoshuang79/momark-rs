//! 插件管理器：安装（索引 / git / `.mmplugin` / 本地目录）、更新、回退、开关、授权、卸载与列表。
//!
//! 目录布局（`root` 一般是 `<配置目录>/plugins`）：
//!
//! ```text
//! root/installed/<id>/   当前版本（目录名必须等于插件 id，Momark 的校验要求）
//! root/previous/<id>/    上一版本，用于「回退上一版」
//! root/staging/          解包与校验的临时区
//! root/state.json        开关、授权、来源、更新策略
//! data_root/<id>/        插件私有数据（卸载时可选保留）
//! ```

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use momark_ext::permissions::{RiskLevel, sha256_hex};
use momark_ext::validate::{LoadedExtension, load_dir};
use momark_ext::{MANIFEST_FILE, Tier};

use crate::index::IndexEntry;
use crate::package::{pack_dir, unpack};
use crate::signature::{OFFICIAL_KEYS, Verification, verify_dir_with};
use crate::state::{PluginRecord, Source, State};

/// 官方保留的命名空间。
pub const OFFICIAL_NAMESPACE: &str = "momark";

/// 一个内置官方插件：清单文本随程序编译。
#[derive(Debug, Clone, Copy)]
pub struct Builtin {
    /// 插件 id（与清单一致）。
    pub id: &'static str,
    /// `momark-plugin.toml` 全文。
    pub manifest: &'static str,
    /// 默认是否启用。
    pub default_enabled: bool,
}

/// 列表里的一项。
#[derive(Debug, Clone)]
pub struct PluginInfo {
    /// 插件 id。
    pub id: String,
    /// 展示名。
    pub name: String,
    /// 版本。
    pub version: String,
    /// 描述。
    pub description: String,
    /// 作者。
    pub author: String,
    /// 来源。
    pub source: Source,
    /// 官方（内置或官方签名）。
    pub official: bool,
    /// 是否启用。
    pub enabled: bool,
    /// 风险等级。
    pub risk: RiskLevel,
    /// L0 或 L1。
    pub tier: Tier,
    /// 当前清单的权限指纹。
    pub permissions_hash: String,
    /// L1 插件是否需要（重新）授权才能运行。
    pub needs_grant: bool,
    /// 可回退的上一版本。
    pub previous: Option<String>,
    /// 解析后的扩展（内置插件只有清单，没有目录）。
    pub manifest: momark_ext::manifest::Manifest,
    /// 插件目录（内置插件为 `None`）。
    pub dir: Option<PathBuf>,
}

/// 安装或更新的结果，供界面向用户展示与确认。
#[derive(Debug, Clone)]
pub struct InstallReport {
    /// 插件 id。
    pub id: String,
    /// 新版本。
    pub version: String,
    /// 被替换的旧版本。
    pub upgraded_from: Option<String>,
    /// 验签结果。
    pub verification: Verification,
    /// 风险等级。
    pub risk: RiskLevel,
    /// 是否需要用户授权后才能启用（L1 且未授权，或权限比上次授权时扩大）。
    pub needs_grant: bool,
}

/// 插件管理器。
pub struct Manager {
    root: PathBuf,
    data_root: PathBuf,
    builtins: Vec<Builtin>,
    keys: Vec<(String, String)>,
    /// 当前状态。
    pub state: State,
}

impl Manager {
    /// 打开插件根目录（不存在时创建）。
    pub fn open(
        root: impl Into<PathBuf>,
        data_root: impl Into<PathBuf>,
        builtins: &[Builtin],
    ) -> Self {
        let root = root.into();
        let _ = fs::create_dir_all(root.join("installed"));
        let state = State::load(&root.join("state.json"));
        let keys = OFFICIAL_KEYS
            .iter()
            .map(|k| (k.key_id.to_owned(), k.public_hex.to_owned()))
            .collect();
        let mut manager = Self {
            root,
            data_root: data_root.into(),
            builtins: builtins.to_vec(),
            keys,
            state,
        };
        manager.register_builtins();
        manager
    }

    /// 替换信任的公钥表（测试或私有部署用）。
    pub fn with_keys(mut self, keys: Vec<(String, String)>) -> Self {
        self.keys = keys;
        self
    }

    fn register_builtins(&mut self) {
        for b in &self.builtins {
            let version = momark_ext::parse_manifest(b.manifest)
                .map(|m| m.version)
                .unwrap_or_default();
            let record = self
                .state
                .plugins
                .entry(b.id.to_owned())
                .or_insert_with(|| PluginRecord {
                    enabled: b.default_enabled,
                    source: Source::Builtin,
                    version: version.clone(),
                    official: true,
                    granted_hash: None,
                    auto_update: Default::default(),
                    pinned: false,
                    previous: None,
                });
            record.version = version;
            record.official = true;
            record.source = Source::Builtin;
        }
    }

    fn state_path(&self) -> PathBuf {
        self.root.join("state.json")
    }

    /// 保存状态。
    ///
    /// # Errors
    ///
    /// 写盘失败时返回错误。
    pub fn save(&self) -> Result<(), String> {
        self.state.save(&self.state_path())
    }

    /// 插件私有数据目录（按需创建）。
    pub fn data_dir(&self, id: &str) -> PathBuf {
        let dir = self.data_root.join(id);
        let _ = fs::create_dir_all(&dir);
        dir
    }

    /// 插件私有数据根目录（供 [`momark_plugin_runtime::LocalHostServices`] 绑定）。
    pub fn data_root(&self) -> &Path {
        &self.data_root
    }

    /// 校验指定外部 Wasm 插件是否已启用、已授权且目录可读，返回插件信息与根目录。
    ///
    /// # Errors
    ///
    /// 插件不存在、为内置插件、未启用或尚未完成权限授权时返回面向用户的错误说明。
    pub fn runnable_plugin(&self, id: &str) -> Result<(PluginInfo, PathBuf), String> {
        let info = self.get(id).ok_or_else(|| format!("没有插件 {id}"))?;
        if matches!(info.source, Source::Builtin) {
            return Err(format!("{id} 是内置插件，不由 Wasm 运行时调度"));
        }
        if info.needs_grant {
            return Err(format!(
                "插件 {id} 尚未完成权限授权：请先运行 `momark plugin grant {id}`"
            ));
        }
        if !info.enabled {
            return Err(format!(
                "插件 {id} 当前已关闭：请先运行 `momark plugin enable {id}`"
            ));
        }
        let dir = info
            .dir
            .clone()
            .ok_or_else(|| format!("插件 {id} 缺少本地目录"))?;
        Ok((info, dir))
    }

    fn installed_dir(&self, id: &str) -> PathBuf {
        self.root.join("installed").join(id)
    }

    fn previous_dir(&self, id: &str) -> PathBuf {
        self.root.join("previous").join(id)
    }

    fn keys_ref(&self) -> Vec<(&str, &str)> {
        self.keys
            .iter()
            .map(|(a, b)| (a.as_str(), b.as_str()))
            .collect()
    }

    /// 插件当前生效的目录（开发模式指向源目录）。
    pub fn plugin_dir(&self, id: &str) -> Option<PathBuf> {
        match &self.state.plugins.get(id)?.source {
            Source::Builtin => None,
            Source::Dev { path } => Some(PathBuf::from(path)),
            _ => Some(self.installed_dir(id)),
        }
    }

    /// 列出全部插件（内置在前，其余按 id 排序）。
    pub fn list(&self) -> Vec<PluginInfo> {
        let mut out = Vec::new();
        for b in &self.builtins {
            let Ok(manifest) = momark_ext::parse_manifest(b.manifest) else {
                continue;
            };
            let record = self.state.plugins.get(b.id);
            let hash = momark_ext::permissions::permissions_hash(manifest.permissions.as_ref());
            out.push(PluginInfo {
                id: manifest.id.clone(),
                name: manifest.name.clone(),
                version: manifest.version.clone(),
                description: manifest.description.clone(),
                author: manifest.author.clone(),
                source: Source::Builtin,
                official: true,
                enabled: record.is_none_or(|r| r.enabled),
                risk: momark_ext::permissions::risk_level(&manifest, false),
                tier: manifest.tier(),
                permissions_hash: hash,
                // 内置官方插件随程序审核发布，不需要逐个授权。
                needs_grant: false,
                previous: None,
                manifest,
                dir: None,
            });
        }
        for (id, record) in &self.state.plugins {
            if matches!(record.source, Source::Builtin) {
                continue;
            }
            let Some(dir) = self.plugin_dir(id) else {
                continue;
            };
            let (Some(loaded), _) = load_dir(&dir) else {
                continue;
            };
            out.push(info_from(id, record, loaded, dir));
        }
        out
    }

    /// 某插件的信息。
    pub fn get(&self, id: &str) -> Option<PluginInfo> {
        self.list().into_iter().find(|p| p.id == id)
    }

    /// 从 `.mmplugin` 字节安装或更新。
    ///
    /// # Errors
    ///
    /// 包损坏、清单不合法、冒用官方命名空间、或写盘失败时返回错误。
    pub fn install_package(
        &mut self,
        bytes: &[u8],
        source: Source,
    ) -> Result<InstallReport, String> {
        let staging = self.root.join("staging");
        let _ = fs::remove_dir_all(&staging);
        let unpack_dir = staging.join("incoming");
        unpack(bytes, &unpack_dir)?;
        let manifest_text = fs::read_to_string(unpack_dir.join(MANIFEST_FILE))
            .or_else(|_| fs::read_to_string(unpack_dir.join(momark_ext::LEGACY_MANIFEST_FILE)))
            .map_err(|_| "插件包里没有 momark-plugin.toml".to_owned())?;
        let manifest = momark_ext::parse_manifest(&manifest_text)?;
        let id = manifest.id.clone();
        if !momark_ext::valid_id(&id) {
            return Err(format!("插件 id 不合法：{id}"));
        }
        let named = staging.join(&id);
        fs::rename(&unpack_dir, &named).map_err(|e| e.to_string())?;
        let (loaded, diag) = load_dir(&named);
        let Some(loaded) = loaded else {
            let _ = fs::remove_dir_all(&staging);
            return Err(format!("插件校验未通过：{}", diag.errors.join("；")));
        };
        if loaded.manifest.contributes_builtin_runner() {
            let _ = fs::remove_dir_all(&staging);
            return Err("只有编进主程序的官方插件可以使用 builtin 执行器".to_owned());
        }
        let verification = verify_dir_with(&named, &self.keys_ref());
        if let Verification::Invalid(reason) = &verification {
            let _ = fs::remove_dir_all(&staging);
            return Err(format!("插件签名无效：{reason}"));
        }
        let official = verification.is_official();
        if is_official_namespace(&id) && !official {
            let _ = fs::remove_dir_all(&staging);
            return Err(format!(
                "`{OFFICIAL_NAMESPACE}.*` 命名空间只能安装官方签名的插件"
            ));
        }
        if self.builtins.iter().any(|b| b.id == id) {
            let _ = fs::remove_dir_all(&staging);
            return Err(format!("{id} 是内置插件，不能从外部安装覆盖"));
        }

        let current = self.installed_dir(&id);
        let previous = self.previous_dir(&id);
        let old = self.state.plugins.get(&id).cloned();
        if current.exists() {
            let _ = fs::remove_dir_all(&previous);
            fs::create_dir_all(previous.parent().unwrap_or(&self.root))
                .map_err(|e| e.to_string())?;
            fs::rename(&current, &previous).map_err(|e| e.to_string())?;
        }
        fs::create_dir_all(current.parent().unwrap_or(&self.root)).map_err(|e| e.to_string())?;
        fs::rename(&named, &current).map_err(|e| e.to_string())?;
        let _ = fs::remove_dir_all(&staging);

        let needs_grant = loaded.tier == Tier::L1
            && old.as_ref().and_then(|r| r.granted_hash.as_deref())
                != Some(loaded.permissions_hash.as_str());
        let record = PluginRecord {
            // L0 装上即用；L1 需要授权后启用；权限扩大时暂停，等重新授权。
            enabled: if loaded.tier == Tier::L0 {
                old.as_ref().is_none_or(|r| r.enabled)
            } else {
                !needs_grant && old.as_ref().is_some_and(|r| r.enabled)
            },
            source,
            version: loaded.manifest.version.clone(),
            official,
            granted_hash: old.as_ref().and_then(|r| r.granted_hash.clone()),
            auto_update: old.as_ref().map(|r| r.auto_update).unwrap_or_default(),
            pinned: old.as_ref().is_some_and(|r| r.pinned),
            previous: old
                .as_ref()
                .map(|r| r.version.clone())
                .filter(|_| previous.exists()),
        };
        self.state.plugins.insert(id.clone(), record);
        self.save()?;
        Ok(InstallReport {
            id,
            version: loaded.manifest.version,
            upgraded_from: old.map(|r| r.version),
            verification,
            risk: loaded.risk,
            needs_grant,
        })
    }

    /// 从本地目录安装。`dev = true` 时不复制，直接从该目录加载（开发模式，改动即时生效）。
    ///
    /// # Errors
    ///
    /// 目录不合法或安装失败时返回错误。
    pub fn install_dir(&mut self, dir: &Path, dev: bool) -> Result<InstallReport, String> {
        if dev {
            let (loaded, diag) = load_dir(dir);
            let loaded =
                loaded.ok_or_else(|| format!("插件校验未通过：{}", diag.errors.join("；")))?;
            let id = loaded.manifest.id.clone();
            if is_official_namespace(&id) {
                return Err("开发模式不能使用官方命名空间".to_owned());
            }
            let verification = verify_dir_with(dir, &self.keys_ref());
            self.state.plugins.insert(
                id.clone(),
                PluginRecord {
                    enabled: loaded.tier == Tier::L0,
                    source: Source::Dev {
                        path: dir.display().to_string(),
                    },
                    version: loaded.manifest.version.clone(),
                    official: false,
                    granted_hash: None,
                    auto_update: Default::default(),
                    pinned: true,
                    previous: None,
                },
            );
            self.save()?;
            return Ok(InstallReport {
                id,
                version: loaded.manifest.version,
                upgraded_from: None,
                verification,
                risk: loaded.risk,
                needs_grant: loaded.tier == Tier::L1,
            });
        }
        let bytes = pack_dir(dir)?;
        self.install_package(
            &bytes,
            Source::File {
                path: dir.display().to_string(),
            },
        )
    }

    /// 从 git 仓库安装（浅克隆后按目录安装）。
    ///
    /// # Errors
    ///
    /// 系统没有 git、克隆失败或安装失败时返回错误。
    pub fn install_git(&mut self, url: &str) -> Result<InstallReport, String> {
        if url.starts_with('-') {
            return Err("仓库地址不合法".to_owned());
        }
        let tmp = self.root.join("staging-git");
        let _ = fs::remove_dir_all(&tmp);
        let status = Command::new("git")
            .args(["clone", "--depth", "1", "--", url])
            .arg(&tmp)
            .status()
            .map_err(|e| format!("无法运行 git：{e}"))?;
        if !status.success() {
            let _ = fs::remove_dir_all(&tmp);
            return Err(format!("git clone 失败：{url}"));
        }
        let _ = fs::remove_dir_all(tmp.join(".git"));
        let bytes = pack_dir(&tmp);
        let _ = fs::remove_dir_all(&tmp);
        self.install_package(
            &bytes?,
            Source::Git {
                url: url.to_owned(),
            },
        )
    }

    /// 按索引条目下载并安装（校验 sha256）。
    ///
    /// # Errors
    ///
    /// 下载失败、摘要不符或安装失败时返回错误。
    pub fn install_from_index(
        &mut self,
        entry: &IndexEntry,
        index_url: &str,
    ) -> Result<InstallReport, String> {
        let bytes = crate::index::fetch(&entry.url)?;
        if sha256_hex(&bytes) != entry.sha256.to_ascii_lowercase() {
            return Err(format!("{} 的下载内容与索引里的摘要不符", entry.id));
        }
        self.install_package(
            &bytes,
            Source::Index {
                url: index_url.to_owned(),
            },
        )
    }

    /// 授权：记下当前权限指纹并启用。
    ///
    /// # Errors
    ///
    /// 插件不存在或保存失败时返回错误。
    pub fn grant(&mut self, id: &str) -> Result<(), String> {
        let info = self.get(id).ok_or_else(|| format!("没有插件 {id}"))?;
        let record = self
            .state
            .plugins
            .get_mut(id)
            .ok_or_else(|| format!("没有插件 {id}"))?;
        record.granted_hash = Some(info.permissions_hash);
        record.enabled = true;
        self.save()
    }

    /// 开关插件。L1 插件未授权（或权限扩大后未重新授权）时不能打开。
    ///
    /// # Errors
    ///
    /// 插件不存在、需要授权或保存失败时返回错误。
    pub fn set_enabled(&mut self, id: &str, enabled: bool) -> Result<(), String> {
        let info = self.get(id).ok_or_else(|| format!("没有插件 {id}"))?;
        if enabled && info.needs_grant {
            return Err(format!("{id} 需要先授权"));
        }
        let record = self
            .state
            .plugins
            .get_mut(id)
            .ok_or_else(|| format!("没有插件 {id}"))?;
        record.enabled = enabled;
        self.save()
    }

    /// 回退到上一版本（与当前版本互换，可以再回退回来）。
    ///
    /// # Errors
    ///
    /// 没有上一版本或写盘失败时返回错误。
    pub fn rollback(&mut self, id: &str) -> Result<String, String> {
        let current = self.installed_dir(id);
        let previous = self.previous_dir(id);
        if !previous.exists() {
            return Err(format!("{id} 没有可回退的版本"));
        }
        let swap = self.root.join("staging-swap");
        let _ = fs::remove_dir_all(&swap);
        fs::rename(&current, &swap).map_err(|e| e.to_string())?;
        fs::rename(&previous, &current).map_err(|e| e.to_string())?;
        fs::rename(&swap, &previous).map_err(|e| e.to_string())?;
        let (loaded, _) = load_dir(&current);
        let version = loaded.map(|l| l.manifest.version).unwrap_or_default();
        let verification = verify_dir_with(&current, &self.keys_ref());
        let record = self
            .state
            .plugins
            .get_mut(id)
            .ok_or_else(|| format!("没有插件 {id}"))?;
        record.previous = Some(std::mem::replace(&mut record.version, version.clone()));
        record.official = verification.is_official();
        record.pinned = true;
        self.save()?;
        Ok(version)
    }

    /// 卸载。`keep_data = false` 时一并删除插件私有数据。
    ///
    /// # Errors
    ///
    /// 内置插件不能卸载（只能关闭）；写盘失败时返回错误。
    pub fn uninstall(&mut self, id: &str, keep_data: bool) -> Result<(), String> {
        let record = self
            .state
            .plugins
            .get(id)
            .ok_or_else(|| format!("没有插件 {id}"))?;
        if matches!(record.source, Source::Builtin) {
            return Err(format!("{id} 是内置插件，只能关闭，不能卸载"));
        }
        if !matches!(record.source, Source::Dev { .. }) {
            let _ = fs::remove_dir_all(self.installed_dir(id));
        }
        let _ = fs::remove_dir_all(self.previous_dir(id));
        if !keep_data {
            let _ = fs::remove_dir_all(self.data_root.join(id));
        }
        self.state.plugins.remove(id);
        self.save()
    }

    /// 对照索引找出可更新的插件：(插件 id, 索引条目, 是否应自动更新)。
    pub fn updates(&self, index: &crate::index::Index) -> Vec<(String, IndexEntry, bool)> {
        let mut out = Vec::new();
        for (id, record) in &self.state.plugins {
            if matches!(record.source, Source::Builtin | Source::Dev { .. }) {
                continue;
            }
            let Some(entry) = index.plugins.iter().find(|e| &e.id == id) else {
                continue;
            };
            if crate::index::newer(&entry.version, &record.version) {
                out.push((id.clone(), entry.clone(), record.should_auto_update()));
            }
        }
        out
    }
}

fn is_official_namespace(id: &str) -> bool {
    id.split('.').next() == Some(OFFICIAL_NAMESPACE)
}

fn info_from(id: &str, record: &PluginRecord, loaded: LoadedExtension, dir: PathBuf) -> PluginInfo {
    let needs_grant = loaded.tier == Tier::L1
        && record.granted_hash.as_deref() != Some(loaded.permissions_hash.as_str());
    PluginInfo {
        id: id.to_owned(),
        name: loaded.manifest.name.clone(),
        version: loaded.manifest.version.clone(),
        description: loaded.manifest.description.clone(),
        author: loaded.manifest.author.clone(),
        source: record.source.clone(),
        official: record.official,
        enabled: record.enabled && !needs_grant,
        risk: loaded.risk,
        tier: loaded.tier,
        permissions_hash: loaded.permissions_hash.clone(),
        needs_grant,
        previous: record.previous.clone(),
        manifest: loaded.manifest,
        dir: Some(dir),
    }
}

/// 清单相关的小工具。
trait ManifestExt {
    fn contributes_builtin_runner(&self) -> bool;
}

impl ManifestExt for momark_ext::manifest::Manifest {
    fn contributes_builtin_runner(&self) -> bool {
        use momark_ext::manifest::RunnerKind::Builtin;
        let c = &self.contributes;
        c.block_renderers.iter().any(|x| x.runner.kind == Builtin)
            || c.panels.iter().any(|x| x.runner.kind == Builtin)
            || c.status_items.iter().any(|x| x.runner.kind == Builtin)
            || c.context_actions.iter().any(|x| x.runner.kind == Builtin)
            || c.commands.iter().any(|x| x.runner.kind == Builtin)
            || c.fence_renderers.iter().any(|x| x.runner.kind == Builtin)
    }
}
