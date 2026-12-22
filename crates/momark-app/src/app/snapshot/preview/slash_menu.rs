//! `/` 斜杠菜单的滚动回归：鼠标滚轮、触控板小增量、滚动边界、滚动后点击与键盘跟随。

use super::writing::source_doc;
use super::*;
use crate::app::preview::markdown::suggest::{QUICK_TITLE_H, SUGGEST_VISIBLE, quick_insert_layout};
use momark_render::Rect;
use winit::dpi::PhysicalPosition;
use winit::event::{MouseScrollDelta, TouchPhase};
use winit::keyboard::{Key, NamedKey};

/// 打开 `/` 快速插入列表并绘制一帧。
fn open_slash(app: &mut App) {
    app.track_suggest();
    app.run(momark_editor::Command::Insert("/".into()));
    app.track_suggest();
    paint(app);
    assert!(app.hits.suggest_card.is_some(), "斜杠菜单应已画出");
}

/// 快速插入列表当前的最大滚动距离。
fn max_scroll(app: &App) -> f32 {
    let commands = app
        .quick_insert_commands()
        .expect("当前应是墨记主题的快速插入列表");
    let (_, content) = quick_insert_layout(&commands);
    let card = app.hits.suggest_card.expect("菜单应已画出");
    (content - card.h).max(0.0)
}

fn scroll(app: &App) -> f32 {
    app.preview.markdown.suggest.momark_scroll
}

fn selected(app: &App) -> usize {
    app.preview.markdown.suggest.selected
}

fn renderer_scale(app: &App) -> f64 {
    f64::from(app.frame.renderer.as_ref().unwrap().scale_factor())
}

/// 把鼠标移到菜单中央，送一次逻辑位移为 `logical_y` 的触控板滚动。
fn pixel_wheel(app: &mut App, logical_y: f32) {
    let card = app.hits.suggest_card.expect("菜单应已画出");
    app.on_mouse_move(card.x + card.w / 2.0, card.y + card.h / 2.0);
    let physical = f64::from(logical_y) * renderer_scale(app);
    app.on_wheel_event(
        MouseScrollDelta::PixelDelta(PhysicalPosition::new(0.0, physical)),
        TouchPhase::Moved,
    );
}

/// 把鼠标移到菜单中央，送一次滚轮整格（`notches > 0` 向上，`< 0` 向下）。
fn notch_wheel(app: &mut App, notches: f32) {
    let card = app.hits.suggest_card.expect("菜单应已画出");
    app.on_mouse_move(card.x + card.w / 2.0, card.y + card.h / 2.0);
    app.on_wheel_event(MouseScrollDelta::LineDelta(0.0, notches), TouchPhase::Moved);
}

fn row_rect(app: &App, index: usize) -> Option<Rect> {
    app.hits
        .suggest
        .iter()
        .find(|(_, i)| *i == index)
        .map(|(rect, _)| *rect)
}

/// 第 `index` 项已画出，并且没有被菜单顶部吸顶的分组标题遮住。
fn assert_row_visible(app: &App, index: usize) {
    let card = app.hits.suggest_card.expect("菜单应已画出");
    let rect = row_rect(app, index).unwrap_or_else(|| panic!("第 {index} 项应可见"));
    assert!(
        rect.y >= card.y + QUICK_TITLE_H - 0.6,
        "第 {index} 项被吸顶标题遮住：{rect:?}，卡片 {card:?}"
    );
    assert!(
        rect.bottom() <= card.bottom() + 0.6,
        "第 {index} 项超出卡片底部：{rect:?}，卡片 {card:?}"
    );
}

#[test]
fn mouse_wheel_scrolls_slash_menu_and_clamps_at_both_ends() {
    let (mut app, dir) = source_doc("md-slash-wheel", "");
    app.ui_tokens.is_momark = true;
    open_slash(&mut app);
    let max = max_scroll(&app);
    assert!(max > 0.0);
    assert_eq!(scroll(&app), 0.0);
    assert_eq!(selected(&app), 0);

    // 鼠标滚轮向下滚一格：列表滚动，选中的命令不变。
    notch_wheel(&mut app, -1.0);
    let after = scroll(&app);
    assert!(after > 0.0 && after < max, "{after} / {max}");
    assert_eq!(selected(&app), 0);
    paint(&mut app);

    // 连续向下滚到底停住；再多滚不越界，列表末尾的命令可见。
    for _ in 0..80 {
        notch_wheel(&mut app, -1.0);
    }
    assert!(
        (scroll(&app) - max).abs() < 0.01,
        "{} / {max}",
        scroll(&app)
    );
    paint(&mut app);
    assert!(row_rect(&app, 21).is_some());
    assert!(row_rect(&app, 0).is_none());
    notch_wheel(&mut app, -1.0);
    assert!((scroll(&app) - max).abs() < 0.01);

    // 向上滚回顶部；再多滚不出现负偏移，反向滚动立即生效。
    for _ in 0..80 {
        notch_wheel(&mut app, 1.0);
    }
    assert_eq!(scroll(&app), 0.0);
    notch_wheel(&mut app, 1.0);
    assert_eq!(scroll(&app), 0.0);
    notch_wheel(&mut app, -1.0);
    assert!(scroll(&app) > 0.0);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn trackpad_small_increments_accumulate_in_slash_menu() {
    let (mut app, dir) = source_doc("md-slash-trackpad", "");
    app.ui_tokens.is_momark = true;
    open_slash(&mut app);
    let max = max_scroll(&app);
    let row_before = row_rect(&app, 3).expect("标题 1 可见");

    // 触控板每次只给 0.5 逻辑像素：第一次就应有位移，连续多次按总位移累计。
    pixel_wheel(&mut app, -0.5);
    let first = scroll(&app);
    assert!((first - 0.5).abs() < 0.01, "{first}");
    for _ in 1..40 {
        pixel_wheel(&mut app, -0.5);
    }
    let total = scroll(&app);
    assert!((total - 20.0).abs() < 0.1, "{total}");
    assert!(total < max);
    paint(&mut app);
    let card = app.hits.suggest_card.unwrap();
    assert!(
        app.hits
            .suggest
            .iter()
            .all(|(r, _)| r.y >= card.y + QUICK_TITLE_H)
    );
    let row_after = row_rect(&app, 3).expect("标题 1 仍可见");
    assert!(
        (row_before.y - row_after.y - total).abs() < 0.6,
        "{} / {total}",
        row_before.y - row_after.y
    );

    // 反向小增量同样逐次生效。
    for _ in 0..10 {
        pixel_wheel(&mut app, 0.5);
    }
    assert!((scroll(&app) - 15.0).abs() < 0.1, "{}", scroll(&app));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn clicking_a_row_after_slash_menu_scroll_accepts_that_row() {
    let (mut app, dir) = source_doc("md-slash-click", "");
    app.ui_tokens.is_momark = true;
    open_slash(&mut app);
    assert_eq!(selected(&app), 0);
    assert!(row_rect(&app, 9).is_none(), "滚动前第 10 项不可见");

    pixel_wheel(&mut app, -300.0);
    assert!((scroll(&app) - 300.0).abs() < 0.1, "{}", scroll(&app));
    paint(&mut app);

    // 滚动后第 10 项（表格）出现在可见区域，点击它按该项执行。
    let rect = row_rect(&app, 9).expect("滚动后表格命令应可见");
    super::click(&mut app, (rect.x + rect.w / 2.0, rect.y + rect.h / 2.0));
    assert!(app.preview.markdown.table_picker.is_some());

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn keyboard_navigation_follows_scrolled_slash_menu() {
    let (mut app, dir) = source_doc("md-slash-keyboard", "");
    app.ui_tokens.is_momark = true;
    open_slash(&mut app);
    let max = max_scroll(&app);

    // 先滚到底，选中项仍是第 1 项（在可见范围上方）。
    pixel_wheel(&mut app, -1_000_000.0);
    assert!((scroll(&app) - max).abs() < 0.01);
    paint(&mut app);
    assert_eq!(selected(&app), 0);
    assert!(row_rect(&app, 0).is_none());

    // 上键回绕到最后一项：跟随滚回底部并露出最后一项。
    assert!(app.suggest_key(&Key::Named(NamedKey::ArrowUp)));
    assert_eq!(selected(&app), 21);
    paint(&mut app);
    assert_row_visible(&app, 21);

    // 下键回到第一项：跟随滚回顶部。
    assert!(app.suggest_key(&Key::Named(NamedKey::ArrowDown)));
    assert_eq!(selected(&app), 0);
    assert_eq!(scroll(&app), 0.0);
    paint(&mut app);
    assert_row_visible(&app, 0);

    // 滚到底后按一下下键（第 2 项）：滚回上方，且选中行不被吸顶分组标题遮住。
    pixel_wheel(&mut app, -1_000_000.0);
    assert!(scroll(&app) > 0.0);
    assert!(app.suggest_key(&Key::Named(NamedKey::ArrowDown)));
    assert_eq!(selected(&app), 1);
    paint(&mut app);
    assert_row_visible(&app, 1);
    assert!(scroll(&app) < max);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn default_slash_menu_wheel_drops_overscroll_at_boundaries() {
    let (mut app, dir) = source_doc("md-slash-default-boundary", "");
    app.ui_tokens.is_momark = false;
    open_slash(&mut app);
    let card = app.hits.suggest_card.unwrap();
    let inside = (card.x + 20.0, card.y + 20.0);
    let total = app.preview.markdown.suggest.hits.len();
    let last = total - SUGGEST_VISIBLE;
    let target = app.scroll_target_at(inside.0, inside.1);

    // 向下滚到底停住；再多滚不积欠，界面最后一项可见。
    app.scroll_target_by(target, inside, false, (0.0, -10_000.0));
    assert_eq!(app.preview.markdown.suggest.first, last);
    app.scroll_target_by(target, inside, false, (0.0, -1_000.0));
    assert_eq!(app.preview.markdown.suggest.first, last);

    // 向上滚回顶部；再多滚不积欠，反向滚一格立即生效。
    app.scroll_target_by(target, inside, false, (0.0, 10_000.0));
    assert_eq!(app.preview.markdown.suggest.first, 0);
    app.scroll_target_by(target, inside, false, (0.0, 1_000.0));
    assert_eq!(app.preview.markdown.suggest.first, 0);
    app.scroll_target_by(target, inside, false, (0.0, -30.0));
    assert_eq!(app.preview.markdown.suggest.first, 1);

    let _ = std::fs::remove_dir_all(&dir);
}
