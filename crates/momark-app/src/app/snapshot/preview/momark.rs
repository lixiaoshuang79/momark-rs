//! 墨记 1.x 编辑区浮层与行为的端到端测试：「/」快速插入与表格棋盘、图片工具条、emoji 选择器、
//! 脚注浮条、未保存文档粘贴截图、灰格表格的稳定性。

use super::writing::source_doc;
use super::*;

#[test]
fn momark_quick_insert_lists_1x_items_and_table_opens_the_chessboard() {
    use crate::app::preview::markdown::slash::Slash;
    use crate::app::preview::markdown::suggest::Hit;
    use winit::keyboard::{Key, NamedKey};
    let (mut app, dir) = source_doc("md-quick-insert", "");
    app.ui_tokens.is_momark = true;
    app.track_suggest();
    app.run(momark_editor::Command::Insert("/".into()));
    app.track_suggest();
    let hits = app.preview.markdown.suggest.hits.clone();
    assert_eq!(hits.len(), 22);
    assert_eq!(hits[0], Hit::Command(Slash::Paragraph));
    assert_eq!(hits[9], Hit::Command(Slash::Table));
    paint(&mut app);
    assert!(app.hits.suggest_card.is_some());

    // 「/表格」回车：打开棋盘；方向键选 3 行 × 2 列（含表头），回车插入。
    app.run(momark_editor::Command::Insert("表格".into()));
    app.track_suggest();
    assert_eq!(
        app.preview.markdown.suggest.hits.first(),
        Some(&Hit::Command(Slash::Table))
    );
    paint(&mut app);
    assert!(app.suggest_key(&Key::Named(NamedKey::Enter)));
    assert!(app.preview.markdown.table_picker.is_some());
    paint(&mut app);
    assert!(app.hits.table_picker.is_some());
    for key in [
        NamedKey::ArrowDown,
        NamedKey::ArrowDown,
        NamedKey::ArrowRight,
    ] {
        assert!(app.table_picker_key(&Key::Named(key)));
    }
    assert!(app.table_picker_key(&Key::Named(NamedKey::Enter)));
    assert!(app.preview.markdown.table_picker.is_none());
    let text = app
        .editor
        .active()
        .unwrap()
        .text()
        .rope()
        .unwrap()
        .to_string();
    assert_eq!(text.trim_end(), "|  |  |\n| --- | --- |\n|  |  |\n|  |  |");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn momark_image_toolbar_aligns_images_like_1x() {
    use crate::app::preview::markdown::resize::ImageAction;
    let dir = sample_folder("md-image-align");
    let png = momark_editor::paste::encode_png(220, 140, &[80; 220 * 140 * 4]).unwrap();
    std::fs::write(dir.join("a.png"), png).unwrap();
    let md_path = dir.join("align.md");
    std::fs::write(&md_path, "# 图\n\n![示意](a.png)\n\n后文\n").unwrap();
    let mut app = app_with(&md_path, false);
    app.ui_tokens.is_momark = true;
    paint(&mut app);
    app.set_preview_mode(PreviewMode::Preview);
    settle(&mut app);
    let image = *app.hits.markdown_images.first().expect("图片画出来了");
    assert!(image.momark);
    assert!(image.editable);
    let area = app.preview.markdown.area;
    let overlay = image.overlay_layout(area).unwrap();
    let actions: Vec<ImageAction> = overlay.pill_buttons.iter().map(|(_, a)| *a).collect();
    assert_eq!(
        actions,
        vec![
            ImageAction::Edit,
            ImageAction::Inline,
            ImageAction::AlignLeft,
            ImageAction::AlignCenter,
            ImageAction::AlignRight,
            ImageAction::Delete,
        ]
    );
    assert!(overlay.pill.bottom() <= image.rect.y, "工具条在图片上方");
    assert_eq!(app.image_alignment(image).as_deref(), Some("inline"));
    app.run_image_action(image, ImageAction::AlignCenter);
    let text = app
        .editor
        .active()
        .unwrap()
        .text()
        .rope()
        .unwrap()
        .to_string();
    assert!(
        text.contains("<img src=\"a.png\" alt=\"示意\" data-align=\"center\" />"),
        "{text}"
    );
    paint(&mut app);
    settle(&mut app);
    let image = app.hits.markdown_images[0];
    assert_eq!(app.image_alignment(image).as_deref(), Some("center"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// 墨记 1.x：图片靠点击选中出工具条，不是悬停；双击才看大图；点击图片与工具条
/// 以外的地方收起。
#[test]
fn momark_image_toolbar_opens_on_click_not_hover() {
    let dir = sample_folder("md-image-click-select");
    let png = momark_editor::paste::encode_png(220, 140, &[80; 220 * 140 * 4]).unwrap();
    std::fs::write(dir.join("a.png"), png).unwrap();
    let md_path = dir.join("click.md");
    std::fs::write(&md_path, "# 图\n\n![示意](a.png)\n\n后文\n").unwrap();
    let mut app = app_with(&md_path, false);
    app.ui_tokens.is_momark = true;
    paint(&mut app);
    app.set_preview_mode(PreviewMode::Preview);
    settle(&mut app);
    let image = app.hits.markdown_images[0];
    let center = (image.rect.x + image.rect.w / 2.0, image.rect.y + image.rect.h / 2.0);

    // 单纯悬停不出工具条：选中态为空，画不出工具条矩形。
    app.on_mouse_move(center.0, center.1);
    paint(&mut app);
    assert!(app.preview.markdown.image_selected.is_none(), "悬停不该选中");

    // 单击：选中，不开灯箱。
    super::click(&mut app, center);
    assert_eq!(app.preview.markdown.image_selected, Some(image.rect));
    assert!(app.preview.markdown.diagram.is_none(), "单击不该开灯箱");

    // 点击图片外、工具条以外的地方：收起选中。
    super::click(&mut app, (center.0, center.1 + 300.0));
    assert!(app.preview.markdown.image_selected.is_none(), "点击别处应收起");

    // 双击：开灯箱看大图。
    super::click(&mut app, center);
    super::click(&mut app, center);
    assert!(app.preview.markdown.diagram.is_some(), "双击应开灯箱");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn momark_emoji_picker_opens_inside_a_shortcode_and_replaces_it() {
    use winit::keyboard::{Key, NamedKey};
    let (mut app, dir) = source_doc("md-emoji-picker", "");
    app.ui_tokens.is_momark = true;
    paint(&mut app);
    app.run(momark_editor::Command::Insert("你好 :smil:".into()));
    if let Some(doc) = app.editor.active_mut() {
        let end = doc.text().rope().unwrap().len_chars();
        doc.selection = momark_core::Selection::point(end - 1);
    }
    app.run(momark_editor::Command::Insert("e".into()));
    paint(&mut app);
    let picker = app
        .preview
        .markdown
        .emoji_picker
        .clone()
        .expect("打开选择器");
    assert_eq!(picker.query, "smile");
    assert!(app.hits.emoji_picker.is_some());
    assert!(app.emoji_picker_key(&Key::Named(NamedKey::ArrowRight)));
    assert!(app.emoji_picker_key(&Key::Named(NamedKey::ArrowLeft)));
    assert!(app.emoji_picker_key(&Key::Named(NamedKey::Enter)));
    paint(&mut app);
    assert!(
        app.preview.markdown.emoji_picker.is_none(),
        "选好后不再打开"
    );
    let text = app
        .editor
        .active()
        .unwrap()
        .text()
        .rope()
        .unwrap()
        .to_string();
    assert_eq!(text.trim_end(), "你好 :smile:");

    // 光标移进已有的短码不打开（只在输入时打开）。
    if let Some(doc) = app.editor.active_mut() {
        doc.selection = momark_core::Selection::point(6);
    }
    paint(&mut app);
    assert!(app.preview.markdown.emoji_picker.is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn momark_footnote_reference_opens_the_1x_footnote_tool() {
    let dir = sample_folder("md-footnote-tool");
    let md_path = dir.join("fn.md");
    std::fs::write(&md_path, "正文[^1]。\n\n[^1]: 这是脚注内容。\n").unwrap();
    let mut app = app_with(&md_path, false);
    app.ui_tokens.is_momark = true;
    paint(&mut app);
    app.set_preview_mode(PreviewMode::Preview);
    settle(&mut app);
    let index = app
        .hits
        .markdown_links
        .iter()
        .position(|(_, url)| url.starts_with("#fn-"))
        .expect("脚注编号是链接");
    app.open_markdown_link(index);
    let (_, url, text) = app
        .preview
        .markdown
        .footnote_tool
        .clone()
        .expect("弹出脚注浮条");
    assert!(url.starts_with("#fn-"));
    assert!(text.contains("这是脚注内容"), "{text}");
    paint(&mut app);
    let (_, button) = app.hits.footnote_tool.expect("画出浮条");
    super::click(
        &mut app,
        (button.x + button.w / 2.0, button.y + button.h / 2.0),
    );
    assert!(app.preview.markdown.footnote_tool.is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn momark_pasted_images_of_unsaved_drafts_go_to_the_global_folder() {
    let (mut app, dir) = source_doc("md-paste-untitled", "");
    app.ui_tokens.is_momark = true;
    let folder = dir.join("global-images");
    let png = momark_editor::paste::encode_png(4, 4, &[200; 4 * 4 * 4]).unwrap();
    app.paste_image_into(&png, &folder);
    let files: Vec<_> = std::fs::read_dir(&folder).unwrap().flatten().collect();
    assert_eq!(files.len(), 1);
    let text = app
        .editor
        .active()
        .unwrap()
        .text()
        .rope()
        .unwrap()
        .to_string();
    let abs = files[0].path().to_string_lossy().into_owned();
    assert!(
        text.contains(&abs) || text.contains(&abs.replace(' ', "%20")),
        "{text}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn cells_table_keeps_its_height_and_arrows_visit_every_row() {
    use winit::keyboard::{Key, NamedKey};
    let text = "# 表\n\n前文。\n\n| 名称 | 数量 |\n| --- | --- |\n| 苹果 | 3 |\n| 梨 | 5 |\n| 桃 | 7 |\n\n后文。\n";
    let (mut app, dir) = live_doc("md-cells-stable", text);
    let height = app.preview.markdown.height;
    let pos = text
        .find("前文")
        .map(|b| text[..b].chars().count() + 1)
        .unwrap();
    app.editor.active_mut().unwrap().selection = momark_core::Selection::point(pos);
    settle(&mut app);
    let line = |app: &App| {
        let d = app.editor.active().unwrap();
        let r = d.text().rope().unwrap();
        r.char_to_line(d.selection.head)
    };
    let mut down = vec![line(&app)];
    for _ in 0..5 {
        let _ = app.markdown_key(&Key::Named(NamedKey::ArrowDown), false);
        settle(&mut app);
        down.push(line(&app));
        assert_eq!(
            app.preview.markdown.height, height,
            "光标进出表格不改变高度"
        );
    }
    // 前文 → 表头 → 三行 → 后文，跳过分隔行与空行，不漏行。
    assert_eq!(down, vec![2, 4, 6, 7, 8, 10]);
    // 在单元格里打字也不改变高度。
    let cell = text
        .find("苹果")
        .map(|b| text[..b].chars().count() + 2)
        .unwrap();
    app.editor.active_mut().unwrap().selection = momark_core::Selection::point(cell);
    for ch in "很甜".chars() {
        app.run(momark_editor::Command::Insert(ch.to_string()));
        settle(&mut app);
        assert_eq!(app.preview.markdown.height, height);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// 用户实报：灰格表格里点进带 `**`、`` ` `` 标记的单元格时，偶尔整表高度变化一行（表格下方
/// 内容跟着滑动）。本测试未能让这个偶发问题复现，但顺带测出并修掉一处真实的测量/排版不一致：
/// 正在编辑的单元格显出标记后按 `keep_spaces: true` 排版（原文空格原样保留），测量列宽时却仍按
/// `keep_spaces: false` 估算（空格当普通可折行文本处理），两者对含连续空格的单元格给出的宽度
/// 不一致。覆盖含连续空格的粗体与行内代码单元格，防止这处不一致回归。
#[test]
fn cells_table_reveals_markdown_markers_without_wrapping() {
    let text = "前文。\n\n\
                | 名称 | 备注 |\n\
                | --- | --- |\n\
                | **特别  长  的  粗体名称** | 一 |\n\
                | `git  commit  --amend` | 二 |\n\n\
                后文。\n";
    let (mut app, dir) = live_doc("md-cells-markers", text);
    let height = app.preview.markdown.height;

    let caret_in = |app: &mut App, needle: &str| {
        let bold_body = "特别  长  的  粗体名称";
        let code_body = "git  commit  --amend";
        let body = if needle == "bold" { bold_body } else { code_body };
        let pos = text
            .find(body)
            .map(|b| text[..b].chars().count() + body.chars().count() / 2)
            .unwrap();
        app.editor.active_mut().unwrap().selection = momark_core::Selection::point(pos);
        settle(app);
    };

    caret_in(&mut app, "bold");
    assert_eq!(
        app.preview.markdown.height, height,
        "光标进入 **粗体** 单元格显出星号后，表格不应多出一行高度"
    );

    // 光标移开，标记收起，高度应当原样恢复。
    app.editor.active_mut().unwrap().selection = momark_core::Selection::point(0);
    settle(&mut app);
    assert_eq!(app.preview.markdown.height, height, "光标移开后高度应当复原");

    caret_in(&mut app, "code");
    assert_eq!(
        app.preview.markdown.height, height,
        "光标进入反引号代码单元格显出反引号后，表格不应多出一行高度"
    );

    let _ = std::fs::remove_dir_all(&dir);
}
