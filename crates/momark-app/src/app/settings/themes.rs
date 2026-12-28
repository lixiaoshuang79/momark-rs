//! 外观页主题选择、随机主题预览与自定义主题管理。

use std::sync::Arc;

use momark_i18n::t;
use momark_theme::{Scheme, ThemeLocks, ThemeRecipe};

use super::*;
use crate::theme::registry::ThemeRegistry;

/// 外观设置页「随机主题」的临时预览状态。
#[derive(Debug, Default)]
pub(crate) struct ThemeMixerState {
    pub recipe: Option<ThemeRecipe>,
    pub seed: u64,
}

impl App {
    /// 返回「浅色主题 / 深色主题」下拉框当前展示的名称。
    pub(crate) fn theme_dropdown_label(&self, dark: bool) -> String {
        if let Some(recipe) = &self.settings.theme_mixer.recipe
            && recipe.dark == dark
        {
            let zh = momark_i18n::locale() == momark_i18n::Locale::ZhCn;
            let title = recipe.summary(zh).title;
            return format!("{title} · {}", t!("settings-theme-mix-previewing"));
        }
        self.themes
            .select(self.configured_theme(dark), dark)
            .meta
            .name
            .clone()
    }

    /// 若当前槽位选用的是已安装的自定义主题，返回它在 `ThemeRegistry::custom` 中的索引。
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn active_custom_theme_index(&self, dark: bool) -> Option<usize> {
        let active_id = self
            .themes
            .select(self.configured_theme(dark), dark)
            .meta
            .id
            .clone();
        self.themes
            .custom_entries(dark)
            .find(|(_, theme)| theme.meta.id == active_id)
            .map(|(index, _)| index)
    }

    /// 选择内建主题（`dark` 为槽位极性，`index` 为内置列表下标）。
    pub(crate) fn select_builtin_theme(&mut self, dark: bool, index: usize) {
        let Some(theme) = ThemeRegistry::builtins(dark).get(index) else {
            return;
        };
        self.apply_selected_theme_id(dark, theme.meta.id.clone(), theme.meta.name.clone());
    }

    /// 从主菜单选一套内置主题：立即切到该主题对应的明暗外观，并写回配置。
    pub(crate) fn select_builtin_theme_now(&mut self, dark: bool, index: usize) {
        let Some(theme) = ThemeRegistry::builtins(dark).get(index) else {
            return;
        };
        self.clear_theme_preview();
        let id = theme.meta.id.clone();
        if dark {
            self.config.dark_theme = Some(id);
        } else {
            self.config.light_theme = Some(id);
        }
        let choice = if dark {
            ThemeChoice::Dark
        } else {
            ThemeChoice::Light
        };
        self.config.theme = Some(choice);
        self.apply_theme(choice);
        self.save_config();
        self.request_redraw();
    }

    /// 选择自定义主题（`dark` 为槽位极性，`custom_index` 指向 `ThemeRegistry::custom`）。
    pub(crate) fn select_custom_theme(&mut self, dark: bool, custom_index: usize) {
        let Some(theme) = self.themes.custom_by_index(custom_index) else {
            return;
        };
        self.apply_selected_theme_id(dark, theme.meta.id.clone(), theme.meta.name.clone());
    }

    fn apply_selected_theme_id(&mut self, dark: bool, id: String, name: String) {
        self.clear_theme_preview();
        if dark {
            self.config.dark_theme = Some(id);
        } else {
            self.config.light_theme = Some(id);
        }
        self.apply_theme(self.theme_choice);
        self.save_config();
        if self.theme_choice == ThemeChoice::Auto && self.palette.dark != dark {
            self.flash(if dark {
                t!("settings-theme-used-when-dark", name = name)
            } else {
                t!("settings-theme-used-when-light", name = name)
            });
        }
        self.request_redraw();
    }

    /// 生成一套纯随机主题并实时预览，允许连续重复点击直接切换到下一套。
    pub(crate) fn shuffle_theme_mix(&mut self) {
        let dark = self.palette.dark;
        let next_seed = self.next_theme_mix_seed();
        let installed: Vec<&str> = {
            #[cfg(not(target_arch = "wasm32"))]
            {
                momark_render::installed_fonts()
                    .iter()
                    .map(|f| f.name.as_str())
                    .collect()
            }
            #[cfg(target_arch = "wasm32")]
            {
                Vec::new()
            }
        };
        let recipe = momark_theme::generator::randomize(
            next_seed,
            dark,
            &ThemeLocks::default(),
            self.settings.theme_mixer.recipe.as_ref(),
            &installed,
        );
        let theme = Arc::new(recipe.build_theme());
        self.settings.theme_mixer.recipe = Some(recipe);
        self.theme_preview = Some(theme);
        self.theme_preview_rev = self.theme_preview_rev.wrapping_add(1);
        self.set_theme(if self.palette.dark {
            winit::window::Theme::Dark
        } else {
            winit::window::Theme::Light
        });
        self.request_redraw();
    }

    /// 放弃随机主题草稿并还原到当前已保存的主题。
    pub(crate) fn reset_theme_mix(&mut self) {
        self.clear_theme_preview();
        self.request_redraw();
    }

    /// 清除任何临时随机预览主题；若原本处于预览状态则恢复对应已选主题。
    pub(crate) fn clear_theme_preview(&mut self) {
        self.settings.theme_mixer.recipe = None;
        if self.theme_preview.take().is_some() {
            self.theme_preview_rev = self.theme_preview_rev.wrapping_add(1);
            self.apply_theme(self.theme_choice);
        }
    }

    fn next_theme_mix_seed(&mut self) -> u64 {
        let state = &mut self.settings.theme_mixer.seed;
        if *state == 0 {
            #[cfg(not(target_arch = "wasm32"))]
            let entropy = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0x517C_C1B7_2722_0A95, |d| d.as_nanos() as u64);
            #[cfg(target_arch = "wasm32")]
            let entropy = 0x517C_C1B7_2722_0A95_u64;
            *state = entropy ^ 0x9E37_79B9_7F4A_7C15;
        } else {
            *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        }
        *state
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[allow(
        clippy::disallowed_methods,
        reason = "themes live in the local application configuration directory"
    )]
    /// 将当前随机主题草稿导出为 `theme.toml` 并安装到本地主题目录。
    pub(crate) fn save_theme_mix(&mut self) {
        let Some(recipe) = self.settings.theme_mixer.recipe.clone() else {
            return;
        };
        let zh = momark_i18n::locale() == momark_i18n::Locale::ZhCn;
        let summary = recipe.summary(zh);
        let result = crate::theme::registry::ensure_directory()
            .map_err(|e| e.to_string())
            .and_then(|root| {
                let mut salt = (recipe.seed & 0xFFFF) as u32;
                let id = loop {
                    let candidate = format!("custom.mix-{salt:04x}");
                    if !root.join(&candidate).exists() {
                        break candidate;
                    }
                    salt = (salt + 1) & 0xFFFF;
                };
                let source = recipe.to_toml(&id, &summary.title);
                crate::theme::install::from_toml(&id, &source, &root)
            });
        match result {
            Ok(id) => {
                self.settings.theme_mixer.recipe = None;
                self.theme_preview = None;
                self.theme_preview_rev = self.theme_preview_rev.wrapping_add(1);
                self.reload_themes();
                if recipe.dark {
                    self.config.dark_theme = Some(id);
                } else {
                    self.config.light_theme = Some(id);
                }
                self.apply_theme(self.theme_choice);
                self.save_config();
                self.notify(
                    NoticeKind::Done,
                    t!("settings-theme-mix-saved", name = summary.title),
                );
            }
            Err(error) => {
                self.notify(
                    NoticeKind::Error,
                    t!("settings-theme-install-failed", error = error),
                );
            }
        }
        self.request_redraw();
    }

    #[cfg(target_arch = "wasm32")]
    pub(crate) fn save_theme_mix(&mut self) {}

    #[cfg(not(target_arch = "wasm32"))]
    pub(in crate::app) fn install_theme_file(&mut self, path: &std::path::Path) {
        self.finish_theme_install(
            crate::theme::registry::ensure_directory()
                .map_err(|e| e.to_string())
                .and_then(|root| crate::theme::install::local(path, &root)),
        );
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn finish_theme_install(&mut self, result: Result<String, String>) {
        match result {
            Ok(id) => {
                self.reload_themes();
                if let Some(theme) = self.themes.find_custom(&id).cloned() {
                    match theme.meta.scheme {
                        Scheme::Auto => {
                            self.config.light_theme = Some(id.clone());
                            self.config.dark_theme = Some(id.clone());
                        }
                        Scheme::Light => {
                            self.config.light_theme = Some(id.clone());
                        }
                        Scheme::Dark => {
                            self.config.dark_theme = Some(id.clone());
                        }
                    }
                    self.apply_theme(self.theme_choice);
                    self.save_config();
                }
                self.notify(NoticeKind::Done, t!("settings-theme-installed", id = id));
            }
            Err(error) => self.notify(
                NoticeKind::Error,
                t!("settings-theme-install-failed", error = error),
            ),
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(in crate::app) fn reveal_custom_theme(&mut self, custom_index: usize) {
        let Some(theme) = self.themes.custom_by_index(custom_index) else {
            return;
        };
        let path = if self.themes.is_user_theme_index(custom_index) {
            momark_config::files::themes_dir().map(|root| root.join(&theme.meta.id))
        } else {
            self.extensions.effective_dir()
        };
        let result = path
            .ok_or_else(|| std::io::Error::from(std::io::ErrorKind::NotFound))
            .and_then(|path| crate::system::open_with_default_app(&path));
        if let Err(error) = result {
            self.flash(t!("settings-link-open-failed", error = error.to_string()));
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(in crate::app) fn remove_custom_theme(&mut self, custom_index: usize) {
        if !self.themes.is_user_theme_index(custom_index) {
            return;
        }
        let Some(id) = self
            .themes
            .custom_by_index(custom_index)
            .map(|theme| theme.meta.id.clone())
        else {
            return;
        };
        let result = momark_config::files::themes_dir()
            .ok_or_else(|| "Theme directory not found.".to_owned())
            .and_then(|root| crate::theme::install::remove(&id, &root));
        match result {
            Ok(()) => {
                if self.config.light_theme.as_deref() == Some(id.as_str()) {
                    self.config.light_theme = None;
                }
                if self.config.dark_theme.as_deref() == Some(id.as_str()) {
                    self.config.dark_theme = None;
                }
                self.reload_themes();
                self.apply_theme(self.theme_choice);
                self.save_config();
                self.notify(NoticeKind::Done, t!("settings-theme-removed", id = id));
            }
            Err(error) => {
                self.notify(
                    NoticeKind::Error,
                    t!("settings-theme-remove-failed", error = error),
                );
            }
        }
    }
}
