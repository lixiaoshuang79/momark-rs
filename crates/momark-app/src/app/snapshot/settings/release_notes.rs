use super::*;

/// 设置里没有「更新日志」入口：通用页不列出、搜索也找不到，版本号仍然显示。
#[test]
fn general_settings_has_no_release_notes_entry() {
    let mut app = blank_app(false);
    app.open_settings();
    app.settings_show_page(SettingsPage::General);
    paint(&mut app);
    let layout = app.settings_layout();
    assert!(layout.row(Setting::Version).is_some());
    for row in &layout.rows {
        let label = row.setting.label();
        assert!(
            label != "更新日志" && label != "Release Notes",
            "unexpected row: {label}"
        );
    }
    assert!(crate::layout::Setting::found("更新日志", app.settings_modules()).is_empty());
    assert!(crate::layout::Setting::found("release notes", app.settings_modules()).is_empty());
}
