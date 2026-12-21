//! 外观设置页「主题」顶栏按钮（随机主题 / 保存 / 还原）绘制。

use momark_i18n::t;
use momark_render::Frame;

use super::*;
use crate::layout::{SettingsLayout, SettingsPage, SettingsPart};

pub(super) fn draw(app: &App, frame: &mut Frame<'_>, layout: &SettingsLayout) {
    if layout.page != SettingsPage::Appearance || layout.searching {
        return;
    }
    let clip = layout.body;
    let bar = &layout.theme_bar;
    if bar.shuffle.w <= 0.0 || bar.shuffle.bottom() < clip.y || bar.shuffle.y > clip.bottom() {
        return;
    }

    frame.within(clip, |frame| {
        draw_action_button(
            app,
            frame,
            bar.shuffle,
            t!("settings-theme-mix-shuffle"),
            ButtonRole::Normal,
            true,
            app.settings.hover == Some(SettingsPart::ThemeMixShuffle),
        );
        if let Some(save) = bar.save {
            draw_action_button(
                app,
                frame,
                save,
                t!("settings-theme-mix-save"),
                ButtonRole::Primary,
                true,
                app.settings.hover == Some(SettingsPart::ThemeMixSave),
            );
        }
        if let Some(reset) = bar.reset {
            draw_action_button(
                app,
                frame,
                reset,
                t!("settings-theme-mix-reset"),
                ButtonRole::Normal,
                true,
                app.settings.hover == Some(SettingsPart::ThemeMixReset),
            );
        }
    });
}
