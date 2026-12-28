//! `markdown` 的测试：等待后台解析、读图和绘制完成的辅助方法，以及下载的 SVG 徽章绘制文字。

use super::*;

impl MarkdownPreview {
    /// The revision whose parsed Markdown has been applied to the preview.
    pub(crate) fn parsed_revision(&self) -> Option<u64> {
        self.checked
    }

    /// 测试用：后台还有没做完的解析、读图或画图。
    pub fn is_busy(&self) -> bool {
        self.pending.is_some() || self.images.is_busy()
    }

    /// 测试用：等一个后台结果，最多等 10 秒。
    fn wait(&self) -> Option<Done> {
        self.receiver
            .recv_timeout(std::time::Duration::from_secs(10))
            .ok()
    }
}

impl App {
    /// 测试用：等后台正在做的解析、读图和绘制全部完成并收下结果（绘制一帧可能又提出新的
    /// 任务，调用方再次调用）。
    pub(crate) fn wait_for_markdown(&mut self) {
        self.advance_markdown();
        while self.preview.markdown.is_busy() {
            let done = self.preview.markdown.wait().expect("Markdown 预览超时");
            // 放回通道，按正常路径收下。
            let _ = self.preview.markdown.sender.send(done);
            self.poll_markdown();
        }
    }
}

#[test]
fn file_links_stay_local() {
    let doc = Some(Path::new("/repo/docs/README.md"));
    assert_eq!(
        local_target(doc, "file:///Applications/Calculator.app"),
        Some(PathBuf::from("/Applications/Calculator.app"))
    );
    assert_eq!(
        local_target(doc, "file://host/a%20b.md#top"),
        Some(PathBuf::from("/a b.md"))
    );
    assert_eq!(
        local_target(doc, "guide.md"),
        Some(PathBuf::from("/repo/docs/guide.md"))
    );
    let (abs_guide, abs_file_url, abs_app, abs_img, abs_img_url) = if cfg!(windows) {
        (
            "C:/abs/path/guide.md",
            "file:///C:/Applications/Calculator.app",
            "C:/Applications/Calculator.app",
            "C:/abs/img.png",
            "file:///C:/abs/img.png",
        )
    } else {
        (
            "/abs/path/guide.md",
            "file:///Applications/Calculator.app",
            "/Applications/Calculator.app",
            "/abs/img.png",
            "file:///abs/img.png",
        )
    };
    assert_eq!(
        local_target(None, abs_guide),
        Some(PathBuf::from(abs_guide))
    );
    assert_eq!(
        local_target(None, abs_file_url),
        Some(PathBuf::from(abs_app))
    );
    assert_eq!(local_target(None, "guide.md"), None);
    for url in [
        "https://a.dev",
        "smb://host/share",
        "mailto:a@b.c",
        "data:image/png;base64,AA==",
        "",
    ] {
        assert_eq!(local_target(doc, url), None, "{url}");
    }
    assert!(image_path(None, abs_img, false).is_some());
    assert!(image_path(None, abs_img_url, false).is_some());
    assert_eq!(image_path(None, "./rel.png", false), None);
    let data = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";
    assert!(image_path(None, data, false).is_some());
    assert!(
        matches!(images::parse_data_image_url(data), Some((false, bytes)) if !bytes.is_empty())
    );
    assert!(matches!(
        images::parse_data_image_url("data:image/svg+xml,%3Csvg/%3E"),
        Some((true, bytes)) if bytes == b"<svg/>"
    ));
}

#[test]
fn downloaded_svg_badges_draw_their_text() {
    // 与 shields.io 徽章相同的结构：深色底上写白字。
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="90" height="20"><rect width="90" height="20" fill="#555"/><text x="45" y="14" fill="#fff" font-family="Verdana,DejaVu Sans,sans-serif" font-size="11" text-anchor="middle">Website</text></svg>"##;
    let dir = std::env::temp_dir().join(format!("momark-badge-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("badge");
    std::fs::write(&path, svg).unwrap();
    let picture = load_downloaded(&path).unwrap();
    let pixels = picture.render(90, 20);
    // 底色是 #555，有字的地方是接近白色的像素。
    let light = pixels
        .rgba
        .chunks(4)
        .filter(|p| p[0] > 200 && p[3] > 0)
        .count();
    assert!(light > 20, "{light}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn image_pool_coalesces_loading_batch_and_defers_during_typing() {
    use images::{ImagePool, LoadedImage};
    use momark_preview::image::Dimensions;

    let mut pool = ImagePool::default();
    let p1 = PathBuf::from("/tmp/a.png");
    let p2 = PathBuf::from("/tmp/b.png");
    pool.insert_for_test(p1.clone(), ImageSlot::Loading);
    pool.insert_for_test(p2.clone(), ImageSlot::Loading);
    assert!(pool.has_loading());

    let t0 = web_time::Instant::now();
    let dims = Dimensions {
        width: 100,
        height: 80,
        density: 1,
    };
    assert!(pool.finish_load(p1.clone(), Ok(LoadedImage::Probed(dims, None)), t0));
    assert!(pool.has_loading());
    assert!(!pool.ready_to_relayout(t0));
    assert!(pool.relayout_due().is_some());
    assert!(pool.begin_layout(t0, false).1.is_empty());

    // 超过合并窗口后即使仍有加载中图片也会触发重排。
    let later = t0 + std::time::Duration::from_millis(60);
    assert!(pool.ready_to_relayout(later));

    // 最后一张加载完成后立即可重排，但在打字帧（defer_loaded=true）期间延后到下一 tick。
    let t1 = t0 + std::time::Duration::from_millis(5);
    assert!(pool.finish_load(p2.clone(), Ok(LoadedImage::Probed(dims, None)), t1));
    assert!(!pool.has_loading());
    assert!(pool.ready_to_relayout(t1));
    assert!(pool.begin_layout(t1, true).1.is_empty());
    assert!(pool.relayout_due().is_some());

    let (_, flushed) = pool.begin_layout(t1, false);
    assert_eq!(flushed, vec![p1, p2]);
    assert!(pool.relayout_due().is_none());
}

#[test]
fn probed_image_with_corrupt_body_transitions_to_failed_on_draw() {
    use images::{ImagePool, LoadedImage};
    use momark_preview::image::Dimensions;

    let mut pool = ImagePool::default();
    let p = PathBuf::from("/tmp/corrupt-body.png");
    pool.insert_for_test(p.clone(), ImageSlot::Loading);
    let t0 = web_time::Instant::now();
    assert!(pool.finish_load(
        p.clone(),
        Ok(LoadedImage::Probed(
            Dimensions {
                width: 32,
                height: 32,
                density: 1,
            },
            None,
        )),
        t0,
    ));
    assert!(matches!(
        pool.get(&p),
        Some(ImageSlot::Ready { picture: None, .. })
    ));
    assert_eq!(pool.begin_layout(t0, false).1, vec![p.clone()]);

    pool.begin_drawing_for_test(&p, (32, 32));
    pool.cancel_draw(&p, (32, 32), true);
    assert!(matches!(pool.get(&p), Some(ImageSlot::Failed)));
    let (_, loaded) = pool.begin_layout(t0, false);
    assert_eq!(loaded, vec![p]);
}

#[test]
fn stale_failed_draw_does_not_mark_newer_request_failed() {
    use images::{ImagePool, LoadedImage};
    use momark_preview::image::Dimensions;

    let mut pool = ImagePool::default();
    let p = PathBuf::from("/tmp/stale-fail.png");
    pool.insert_for_test(p.clone(), ImageSlot::Loading);
    let t0 = web_time::Instant::now();
    assert!(pool.finish_load(
        p.clone(),
        Ok(LoadedImage::Probed(
            Dimensions {
                width: 32,
                height: 32,
                density: 1,
            },
            None,
        )),
        t0,
    ));
    pool.begin_drawing_for_test(&p, (100, 50));
    // 上一个排版尺寸的失败结果迟到：不能把正在绘制的新请求判成 Failed。
    pool.cancel_draw(&p, (32, 32), true);
    assert!(
        matches!(pool.get(&p), Some(ImageSlot::Ready { drawing, .. }) if drawing == &[(100, 50)])
    );
    // 当前请求自己失败且没有任何像素时才转为 Failed。
    pool.cancel_draw(&p, (100, 50), true);
    assert!(matches!(pool.get(&p), Some(ImageSlot::Failed)));
}

/// 启动只监听 127.0.0.1 的小型 HTTP 服务；`respond` 收到从 0 起的请求序号，返回完整的 HTTP 响应。
fn serve_http(
    respond: impl Fn(usize) -> Vec<u8> + Send + Sync + 'static,
) -> (String, std::sync::Arc<std::sync::atomic::AtomicUsize>) {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let hits = std::sync::Arc::new(AtomicUsize::new(0));
    let counter = std::sync::Arc::clone(&hits);
    let respond = std::sync::Arc::new(respond);
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { break };
            let counter = std::sync::Arc::clone(&counter);
            let respond = std::sync::Arc::clone(&respond);
            std::thread::spawn(move || {
                use std::io::{Read, Write};
                let mut buf = [0u8; 1024];
                let _ = stream.read(&mut buf);
                let index = counter.fetch_add(1, Ordering::SeqCst);
                let _ = stream.write_all(&respond(index));
                let _ = stream.flush();
            });
        }
    });
    (format!("http://{addr}/pic.svg"), hits)
}

fn svg_http_response() -> Vec<u8> {
    let body = r##"<svg xmlns="http://www.w3.org/2000/svg" width="120" height="80"><rect width="120" height="80" fill="#38f"/></svg>"##;
    format!(
        "HTTP/1.1 200 OK\r\nContent-Type: image/svg+xml\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        body.len(),
        body
    )
    .into_bytes()
}

fn download_test_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("momark-download-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn concurrent_downloads_of_one_image_share_a_single_request() {
    use std::sync::atomic::Ordering;
    use std::time::Duration;

    let (url, hits) = serve_http(|_| {
        std::thread::sleep(Duration::from_millis(250));
        svg_http_response()
    });
    let dir = download_test_dir("shared");
    let path = dir.join("pic.png");

    let (u1, p1) = (url.clone(), path.clone());
    let first = std::thread::spawn(move || super::images::download(&u1, &p1));
    // 等第一个请求进入下载（或在注册表里挂上）后再发第二个请求。
    std::thread::sleep(Duration::from_millis(60));
    let (u2, p2) = (url.clone(), path.clone());
    let second = std::thread::spawn(move || super::images::download(&u2, &p2));

    assert!(first.join().unwrap().is_ok());
    assert!(second.join().unwrap().is_ok());
    assert_eq!(
        hits.load(Ordering::SeqCst),
        1,
        "同一缓存文件只应发起一次下载"
    );
    assert!(path.is_file());

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_failed_download_is_retried_once_and_then_reported() {
    use std::sync::atomic::Ordering;

    // 第一次 500，第二次成功：重试一次后拿到图片。
    let (url, hits) = serve_http(|index| {
        if index == 0 {
            b"HTTP/1.1 500 Internal Server Error\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                .to_vec()
        } else {
            svg_http_response()
        }
    });
    let dir = download_test_dir("retry-ok");
    let path = dir.join("pic.png");
    assert!(super::images::download(&url, &path).is_ok());
    assert_eq!(hits.load(Ordering::SeqCst), 2);
    assert!(path.is_file());
    let _ = std::fs::remove_dir_all(&dir);

    // 连续失败：重试一次后返回错误，不留下不完整的缓存文件或临时文件。
    let (url, hits) = serve_http(|_| {
        b"HTTP/1.1 500 Internal Server Error\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            .to_vec()
    });
    let dir = download_test_dir("retry-fail");
    let path = dir.join("pic.png");
    assert!(super::images::download(&url, &path).is_err());
    assert_eq!(hits.load(Ordering::SeqCst), 2);
    assert!(!path.exists());
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn mismatched_draw_result_clears_the_requested_size_instead_of_getting_stuck() {
    use images::{DRAW_TIMEOUT, ImagePool, ImageSlot};

    let mut pool = ImagePool::default();
    let p = PathBuf::from("/tmp/mismatched-draw.png");
    pool.insert_for_test(
        p.clone(),
        ImageSlot::Ready {
            width: 32,
            height: 16,
            density: 1,
            stamp: None,
            picture: None,
            pixels: Vec::new(),
            drawing: Vec::new(),
            drawing_at: None,
        },
    );
    let now = web_time::Instant::now();
    pool.begin_drawing_for_test(&p, (100, 50));
    let due = pool.draw_due().expect("在途绘制应有超时时刻");
    assert!(due >= now + DRAW_TIMEOUT);
    assert!(due <= web_time::Instant::now() + DRAW_TIMEOUT);

    // 结果尺寸与请求不符：不写入像素，但必须清掉在途登记，下一帧才能重新请求。
    pool.finish_draw(
        &p,
        (100, 50),
        Arc::new(Pixels {
            width: 1,
            height: 1,
            rgba: vec![0; 4],
        }),
    );
    assert!(pool.draw_due().is_none(), "在途登记已清除");
    assert!(
        matches!(pool.get(&p), Some(ImageSlot::Ready { pixels, drawing, .. }) if pixels.is_empty() && drawing.is_empty())
    );

    // 尺寸一致时正常写入像素并结束等待。
    pool.begin_drawing_for_test(&p, (100, 50));
    pool.finish_draw(
        &p,
        (100, 50),
        Arc::new(Pixels {
            width: 100,
            height: 50,
            rgba: vec![0xff; 100 * 50 * 4],
        }),
    );
    assert!(pool.draw_due().is_none());
    assert!(
        matches!(pool.get(&p), Some(ImageSlot::Ready { pixels, .. }) if pixels.len() == 1 && pixels[0].width == 100)
    );
}
