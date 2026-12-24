//! 图片与 SVG 预览的测试：缩放、拖动和分栏预览。

use super::*;

#[test]
fn split_sides_scroll_together() {
    // 文档足够长，两侧都能滚动。
    let dir = sample_folder("md-sync");
    let path = dir.join("LONG.md");
    let text: String = (0..60)
        .map(|i| format!("## 第 {i} 节\n\n第 {i} 节的正文。\n\n"))
        .collect();
    std::fs::write(&path, text).unwrap();
    let mut app = app_with(&path, false);
    paint(&mut app);
    app.set_preview_mode(PreviewMode::Split);
    settle(&mut app);
    let heading_y = |app: &App, i: usize| {
        app.preview
            .markdown
            .anchor_top(&format!("第-{i}-节"))
            .unwrap()
    };

    // 左侧滚到第 20 节的标题（第 80 行）：右侧的第 20 节也到达顶部。
    app.editor.active_mut().unwrap().scroll_line = 80.0;
    paint(&mut app);
    // 差值来自预览顶部的留白。
    let pad = app.preview.markdown.scroll() - heading_y(&app, 20);
    assert!((19.0..=33.0).contains(&pad), "{pad}");

    // 右侧滚到第 22 节：左侧同步到第 88 行。
    let target = heading_y(&app, 22) + pad;
    app.scroll_markdown(app.preview.markdown.scroll() - target);
    paint(&mut app);
    let line = app.editor.active().unwrap().scroll_line;
    assert!((line - 88.0).abs() < 0.5, "{line}");
    // 左侧没有再次滚动，右侧也不会被恢复到对齐位置。
    assert!((app.preview.markdown.scroll() - target).abs() < 1.0);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn clicking_an_image_shows_its_source_above_it() {
    let dir = sample_folder("md-image-click");
    std::fs::write(dir.join("logo.svg"), LOGO).unwrap();
    let path = dir.join("LIVE.md");
    std::fs::write(&path, "前\n\n![标志](logo.svg)\n\n后\n").unwrap();
    let mut app = app_with(&path, false);
    // 这里测的是通用主题悬停出底部胶囊的旧路径；墨记主题下可编辑图片改成点击选中
    // （见 `momark_image_toolbar_aligns_images_like_1x`），与本用例的悬停断言不是一回事。
    app.ui_tokens.is_momark = false;
    paint(&mut app);
    app.set_preview_mode(PreviewMode::Preview);
    settle(&mut app);
    // 直接点击图片打开灯箱预览；关闭后悬停点击底部「编辑源码」按钮，光标进入原文且原文显示在上方。
    let shown = app.preview.markdown.full_text().unwrap();
    let (x, top) = point_of(&app, shown.find('前').unwrap());
    let (_, bottom) = point_of(&app, shown.chars().position(|c| c == '后').unwrap());
    app.on_mouse_move(x + 20.0, (top + bottom) / 2.0 + 20.0);
    app.on_mouse_down(MouseButton::Left);
    app.on_mouse_up(MouseButton::Left);
    assert!(app.preview.markdown.diagram.is_some());
    app.close_diagram_view();

    let image_hit = app.hits.markdown_images[0];
    app.on_mouse_move(image_hit.rect.x + 12.0, image_hit.rect.y + 12.0);
    paint(&mut app);
    let edit_btn = image_hit
        .overlay_layout(app.preview.markdown.area)
        .unwrap()
        .pill_buttons
        .into_iter()
        .find(|(_, a)| *a == crate::app::preview::markdown::resize::ImageAction::Edit)
        .unwrap()
        .0;
    super::click(
        &mut app,
        (edit_btn.x + edit_btn.w / 2.0, edit_btn.y + edit_btn.h / 2.0),
    );
    settle(&mut app);
    let at = app.live_caret_source().unwrap();
    let text = doc_text(&app);
    let image = text.find("![").unwrap();
    assert!((image..=text.find("后").unwrap() - 2).contains(&at), "{at}");
    let shown = app.preview.markdown.full_text().unwrap();
    assert!(shown.contains("![标志](logo.svg)\n"), "{shown:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn remote_images_come_from_the_cache_and_can_be_turned_off() {
    use crate::app::preview::markdown::{ImageSlot, image_path};

    // 一个不会联网的地址：先将已下载的文件放入缓存，预览直接读取缓存。
    let url = format!("https://example.invalid/{}/badge", std::process::id());
    let cached = image_path(None, &url, true).unwrap();
    assert_eq!(image_path(None, &url, false), None);
    std::fs::create_dir_all(cached.parent().unwrap()).unwrap();
    std::fs::write(&cached, LOGO).unwrap();

    let dir = sample_folder("md-remote");
    let path = dir.join("README.md");
    std::fs::write(&path, format!("![徽章]({url})\n")).unwrap();
    let mut app = app_with(&path, false);
    paint(&mut app);
    app.set_preview_mode(PreviewMode::Preview);
    settle(&mut app);
    assert!(matches!(
        app.preview.markdown.images.get(&cached),
        Some(ImageSlot::Ready { pixels, .. }) if !pixels.is_empty()
    ));
    assert_eq!(
        app.preview
            .markdown
            .session
            .layout
            .as_ref()
            .unwrap()
            .chars(),
        0
    );

    // 关闭联网：显示替代文字。
    let mut config = app.config.clone();
    config.markdown_remote_images = Some(false);
    app.adopt_config(config);
    assert_eq!(app.config.markdown_remote_images, Some(false));
    settle(&mut app);
    assert!(app.preview.markdown.images.is_empty());
    let laid = app.preview.markdown.session.layout.as_ref().unwrap();
    assert_eq!(laid.text(0, laid.chars()), "徽章\n");

    let _ = std::fs::remove_file(&cached);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_image_cache_drops_old_and_partial_files() {
    use crate::app::preview::markdown::{CACHE_AGE, clean_cache};
    use web_time::{Duration, SystemTime};

    let dir = sample_folder("md-cache");
    std::fs::write(dir.join("used.png"), b"x").unwrap();
    std::fs::write(dir.join("old.png"), b"x").unwrap();
    std::fs::write(dir.join("half.part123"), b"x").unwrap();
    // 将时间推后 2 小时：未下载完的临时文件视为过期，图片仍保留。
    let later = SystemTime::now() + Duration::from_secs(2 * 3600);
    clean_cache(&dir, later);
    assert!(!dir.join("half.part123").exists());
    assert!(dir.join("old.png").exists());
    // 刚用过的文件更新过修改时间，保留；超过 30 天未用的删除。
    let file = std::fs::File::options()
        .write(true)
        .open(dir.join("used.png"))
        .unwrap();
    file.set_modified(later + CACHE_AGE).unwrap();
    clean_cache(&dir, later + CACHE_AGE + Duration::from_secs(60));
    assert!(dir.join("used.png").exists());
    assert!(!dir.join("old.png").exists());

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn dragging_the_split_divider_resizes_both_halves() {
    use momark_editor::PreviewMode;
    use winit::event::MouseButton;

    let dir = sample_folder("split-divider-drag");
    let path = dir.join("a.csv");
    std::fs::write(&path, "a,b\n1,2\n").unwrap();
    let mut app = app_with(&path, false);
    app.choose_preview_mode(PreviewMode::Split);
    paint(&mut app);
    let (left, divider) = (app.layout.editor.w, app.layout.split_divider);
    assert!(divider.w > 0.0);
    let total = left + app.layout.split.w + 1.0;

    // 按住分隔线向右拖 100：源代码一侧变宽，预览一侧变窄，总宽度不变。
    let (x, y) = (divider.x + divider.w / 2.0, divider.y + divider.h / 2.0);
    app.on_mouse_move(x, y);
    assert_eq!(app.pointer.hover, Hover::SplitDivider);
    app.on_mouse_down(MouseButton::Left);
    app.on_mouse_move(x + 100.0, y);
    app.on_mouse_up(MouseButton::Left);
    paint(&mut app);
    assert!((app.layout.editor.w - (left + 100.0)).abs() <= 1.0);
    assert_eq!(app.layout.editor.w + app.layout.split.w + 1.0, total);

    // 拖到最左边：源代码一侧停在最小宽度，不再变窄。
    let divider = app.layout.split_divider;
    let x = divider.x + divider.w / 2.0;
    app.on_mouse_move(x, y);
    app.on_mouse_down(MouseButton::Left);
    app.on_mouse_move(0.0, y);
    app.on_mouse_up(MouseButton::Left);
    paint(&mut app);
    assert_eq!(app.layout.editor.w, 240.0);

    // 双击分隔线：恢复为左右各占一半。
    let divider = app.layout.split_divider;
    let x = divider.x + divider.w / 2.0;
    app.on_mouse_move(x, y);
    for _ in 0..2 {
        app.on_mouse_down(MouseButton::Left);
        app.on_mouse_up(MouseButton::Left);
    }
    paint(&mut app);
    assert_eq!(app.preview.split_share, None);
    assert_eq!(app.layout.editor.w, left);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn markdown_keeps_only_the_images_on_screen() {
    use crate::app::preview::markdown::ImageSlot;

    // 24 张 800 × 600 的图，每张解码后 1.9 MB；图与图之间有文字，一屏放不下几张。
    const COUNT: usize = 24;
    let dir = sample_folder("md-many-images");
    let rgba = vec![200u8; 800 * 600 * 4];
    let png = momark_editor::paste::encode_png(800, 600, &rgba).unwrap();
    let mut text = String::new();
    for i in 0..COUNT {
        std::fs::write(dir.join(format!("p{i}.png")), &png).unwrap();
        text.push_str(&format!(
            "第 {i} 张图之前的一段文字。\n\n![图 {i}](p{i}.png)\n\n"
        ));
    }
    let path = dir.join("IMAGES.md");
    std::fs::write(&path, text).unwrap();
    let mut app = app_with(&path, false);
    paint(&mut app);
    app.set_preview_mode(PreviewMode::Preview);
    settle(&mut app);

    // 返回（已知宽高的图片数，留有像素的图片，留有解码后图片的张数）。
    let held = |app: &App| {
        let (mut ready, mut drawn, mut decoded) = (0, Vec::new(), 0);
        for (path, slot) in app.preview.markdown.images.iter() {
            if let ImageSlot::Ready {
                picture, pixels, ..
            } = slot
            {
                ready += 1;
                if !pixels.is_empty() {
                    drawn.push(path.file_name().unwrap().to_string_lossy().into_owned());
                }
                decoded += usize::from(picture.is_some());
            }
        }
        drawn.sort();
        (ready, drawn, decoded)
    };

    // 每张图的宽高都已知（排版需要），只有屏幕上的几张留有像素，解码后的图片全部释放。
    let (ready, top, decoded) = held(&app);
    assert_eq!(ready, COUNT);
    assert!(!top.is_empty() && top.len() < COUNT / 2, "{top:?}");
    assert!(top.contains(&"p0.png".to_owned()), "{top:?}");
    assert_eq!(decoded, 0);

    // 滚动到末尾：换成末尾的几张，开头的像素已经释放。
    let end = app.preview.markdown.height;
    app.preview.markdown.scroll_to(end);
    settle(&mut app);
    let (_, bottom, decoded) = held(&app);
    assert!(!bottom.is_empty() && bottom.len() < COUNT / 2, "{bottom:?}");
    assert!(
        bottom.contains(&format!("p{}.png", COUNT - 1)),
        "{bottom:?}"
    );
    assert!(!bottom.contains(&"p0.png".to_owned()), "{bottom:?}");
    assert_eq!(decoded, 0);

    // 滚回开头：已经释放的图片重新读取并绘制。
    app.preview.markdown.scroll_to(0.0);
    settle(&mut app);
    assert_eq!(held(&app).1, top);
}

#[test]
fn sidebar_splitter_drags_both_ways_while_image_lightbox_is_open() {
    let dir = sample_folder("md-image-sidebar-drag");
    std::fs::write(dir.join("logo.svg"), LOGO).unwrap();
    let path = dir.join("LIVE.md");
    std::fs::write(&path, "前\n\n![标志](logo.svg)\n\n后\n").unwrap();

    let mut app = app_with(&path, false);
    // 本用例测的是灯箱打开期间拖侧栏分隔条，与图片工具条的触发方式无关；
    // 用通用主题让单击直接开灯箱，不走墨记的点击选中步骤。
    app.ui_tokens.is_momark = false;
    app.set_sidebar(true);
    app.panels.sidebar.width = 240.0;
    app.set_preview_mode(PreviewMode::Preview);
    settle(&mut app);
    paint(&mut app);

    // 点击 Markdown 中的图片打开灯箱，此时 `view.area` 紧贴侧栏分隔条右缘。
    let image_hit = app.hits.markdown_images[0];
    super::click(&mut app, (image_hit.rect.x + 12.0, image_hit.rect.y + 12.0));
    paint(&mut app);
    let view = app
        .preview
        .markdown
        .diagram
        .as_ref()
        .expect("图片灯箱应已打开");
    assert!(view.area.w > 0.0);

    // 抓住侧栏分隔条先左拖缩小，再不松手向右拖入图片灯箱覆盖区域（`view.area`）。
    let y = app.layout.editor.y + 40.0;
    let start_x = app.layout.splitter.x + app.layout.splitter.w / 2.0;
    app.on_mouse_move(start_x, y);
    app.on_mouse_down(MouseButton::Left);
    app.on_mouse_move(start_x - 40.0, y);
    paint(&mut app);
    assert!(app.panels.sidebar.width < 240.0);

    app.on_mouse_move(start_x + 80.0, y);
    assert!(
        app.panels.sidebar.width > 240.0,
        "右拖跨过灯箱区域后宽度应增大: {}",
        app.panels.sidebar.width
    );
    assert_eq!(
        app.pointer.cursor_icon,
        winit::window::CursorIcon::ColResize
    );
    app.on_mouse_up(MouseButton::Left);
    paint(&mut app);

    // 缩窄后松手，再重新抓住分隔条直接向右拖入 `view.area`，同样能正常拉宽侧栏。
    let narrowed_x = app.layout.splitter.x + app.layout.splitter.w / 2.0;
    app.on_mouse_move(narrowed_x, y);
    app.on_mouse_down(MouseButton::Left);
    app.on_mouse_move(narrowed_x - 60.0, y);
    paint(&mut app);
    app.on_mouse_up(MouseButton::Left);
    paint(&mut app);
    let after_shrink = app.panels.sidebar.width;

    let grab_x = app.layout.splitter.x + app.layout.splitter.w / 2.0;
    app.on_mouse_move(grab_x, y);
    app.on_mouse_down(MouseButton::Left);
    app.on_mouse_move(grab_x + 70.0, y);
    assert!(
        app.panels.sidebar.width > after_shrink,
        "重新右拖后宽度应从 {after_shrink} 增大，实际为 {}",
        app.panels.sidebar.width
    );
    assert_eq!(
        app.pointer.cursor_icon,
        winit::window::CursorIcon::ColResize
    );
    app.on_mouse_up(MouseButton::Left);

    let _ = std::fs::remove_dir_all(&dir);
}

/// 内嵌 HTML 的缩放、拖拽尺寸写回块前的尺寸注释（同 1.x）：没有就插入、有就替换、复位时删除，
/// 光标不动，一次撤销还原。
#[test]
fn embed_frame_meta_is_written_back_before_the_block() {
    use momark_preview::markdown::embed::{self, FrameMeta};
    let html = "<div>\n<script>draw()</script>\n</div>";
    let source = format!("前文\n\n{html}\n\n后文\n");
    let (mut app, dir) = live_doc("md-embed-meta", &source);
    let key = embed::key(html);
    embed::remember(key, html);
    put_caret(&mut app, "后文", true);
    let caret = app.editor.active().unwrap().selection;

    let meta = FrameMeta {
        w: Some(600),
        h: Some(320),
        z: Some(1.1),
    };
    app.apply_embed_meta(key, meta);
    let with_meta = format!("前文\n\n<!--momark-frame w=600 h=320 z=1.1-->\n{html}\n\n后文\n");
    assert_eq!(doc_text(&app), with_meta);
    let moved = app.editor.active().unwrap().selection;
    assert_eq!(
        moved.head,
        caret.head + "<!--momark-frame w=600 h=320 z=1.1-->\n".chars().count()
    );

    // 登记的源码带上注释后，再改是替换那一行。
    embed::remember(
        key,
        &format!("<!--momark-frame w=600 h=320 z=1.1-->\n{html}"),
    );
    app.apply_embed_meta(
        key,
        FrameMeta {
            h: Some(400),
            ..meta
        },
    );
    assert!(doc_text(&app).contains("<!--momark-frame w=600 h=400 z=1.1-->\n<div>"));
    assert_eq!(doc_text(&app).matches("momark-frame").count(), 1);

    // 复位：去掉注释。
    embed::remember(
        key,
        &format!("<!--momark-frame w=600 h=400 z=1.1-->\n{html}"),
    );
    app.apply_embed_meta(key, FrameMeta::default());
    assert_eq!(doc_text(&app), source);
    app.run(momark_editor::Command::Undo);
    assert!(doc_text(&app).contains("h=400"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// 慢速远程图片下载进行中切换标签再切回：同一张图只下载一次，返回后图片正常显示。
#[test]
fn switching_tabs_during_a_slow_remote_download_keeps_the_image() {
    use crate::app::preview::markdown::{ImageSlot, image_path};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let hits = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&hits);
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { break };
            let counter = Arc::clone(&counter);
            std::thread::spawn(move || {
                use std::io::{Read, Write};
                let mut buf = [0u8; 1024];
                let _ = stream.read(&mut buf);
                let index = counter.fetch_add(1, Ordering::SeqCst);
                if index > 0 {
                    // 重复请求立即失败：旧实现里它会先把新槽位标成「读取失败」。
                    let _ = stream.write_all(
                        b"HTTP/1.1 500 Internal Server Error\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                    );
                    let _ = stream.flush();
                    return;
                }
                // 模拟慢速网络：响应前等待一段时间，留出切换标签的窗口。
                std::thread::sleep(std::time::Duration::from_millis(600));
                let body = r##"<svg xmlns="http://www.w3.org/2000/svg" width="120" height="80"><rect width="120" height="80" fill="#38f"/></svg>"##;
                let _ = write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Type: image/svg+xml\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = stream.flush();
            });
        }
    });
    let url = format!("http://{addr}/pic.svg");
    let dir = sample_folder("md-remote-switch");
    let report = dir.join("report.md");
    let other = dir.join("other.md");
    std::fs::write(
        &report,
        format!("<p align=\"center\"><img src=\"{url}\" width=\"26%\"></p>\n"),
    )
    .unwrap();
    std::fs::write(&other, "另一篇文档\n").unwrap();

    let mut app = blank_app(false);
    app.open_path(&report);
    paint(&mut app);
    app.set_preview_mode(PreviewMode::Preview);
    paint(&mut app);
    // 等第一个下载请求到达服务端，再在它返回之前切到另一篇文档并切回。
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while hits.load(Ordering::SeqCst) == 0 && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(hits.load(Ordering::SeqCst) >= 1, "下载请求没有发出");
    app.open_path(&other);
    paint(&mut app);
    app.activate_tab(0);
    paint(&mut app);
    settle(&mut app);

    let cached = image_path(Some(&report), &url, true).unwrap();
    assert_eq!(hits.load(Ordering::SeqCst), 1, "同一张图只应下载一次");
    match app.preview.markdown.images.get(&cached) {
        Some(ImageSlot::Ready { pixels, .. }) => assert!(!pixels.is_empty(), "图片应已绘制"),
        Some(ImageSlot::Failed) => panic!("图片被标成读取失败"),
        Some(ImageSlot::Loading) => panic!("图片仍在加载"),
        None => panic!("图片槽位不存在"),
    }
    let laid = app.preview.markdown.session.layout.as_ref().unwrap();
    assert!(
        !laid.text(0, laid.chars()).contains("图片"),
        "不应显示「图片」替代文字"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
