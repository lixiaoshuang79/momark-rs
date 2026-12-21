//! `theme` 的测试：文件类型图标的识别顺序、各套配色的对比度底线、对比度保护与项目徽章。

use super::*;

#[test]
fn file_kinds_follow_whole_names_then_extensions() {
    use FileGlyph::*;
    let glyph = |name: &str| file_kind(name).0;
    assert_eq!(glyph("photo.HEIC"), Image);
    assert_eq!(glyph("logo.svg"), Image);
    assert_eq!(glyph("song.flac"), Audio);
    assert_eq!(glyph("clip.mov"), Video);
    assert_eq!(glyph("Inter.woff2"), Font);
    assert_eq!(glyph("dist.tar.gz"), Archive);
    assert_eq!(glyph("libfoo.dylib"), Binary);
    assert_eq!(glyph("Cargo.lock"), Lock);
    assert_eq!(glyph("id_ed25519.pub"), Lock);
    // 整个名字先认：没有扩展名的、点开头的、带点的。
    assert_eq!(glyph("Dockerfile"), Docker);
    assert_eq!(glyph("Dockerfile.dev"), Docker);
    assert_eq!(glyph("docker-compose.yml"), Docker);
    assert_eq!(glyph(".dockerignore"), Docker);
    assert_eq!(glyph("Makefile"), Shell);
    assert_eq!(glyph("go.mod"), Package);
    assert_eq!(glyph("package.json"), Package);
    assert_eq!(glyph("Cargo.toml"), Package);
    assert_eq!(glyph(".env.local"), Key);
    assert_eq!(glyph(".gitignore"), Git);
    assert_eq!(glyph(".gitattributes"), Git);
    assert_eq!(glyph("LICENSE"), License);
    assert_eq!(glyph("LICENSE.md"), License);
    assert_eq!(glyph("README.zh-CN.md"), Info);
    assert_eq!(glyph("NOTES.md"), Markdown);
    assert_eq!(glyph("turbo.json"), Json);
    assert_eq!(glyph("config.yaml"), Config);
    assert_eq!(glyph("ruff.toml"), Config);
    assert_eq!(glyph(".editorconfig"), Config);
    // NOTICE 是普通文档，LICENSE 才是许可证。
    assert_eq!(glyph("NOTICE.txt"), Text);
    assert_eq!(glyph("NOTICE"), Text);
    assert_eq!(glyph("COPYING"), License);
    assert_eq!(glyph("COPYING.LESSER"), License);
    assert_eq!(glyph("LICENSE-MIT"), License);
    assert_eq!(glyph("LICENSE_APACHE"), License);
    // 扩展名说明了是什么时不按名字认：这些是代码。
    assert_eq!(glyph("copying.rs"), Letters("RS"));
    assert_eq!(glyph("notice.rs"), Letters("RS"));
    assert_eq!(glyph("readme.py"), Letters("PY"));
    assert_eq!(glyph("license.json"), Json);
    // 扩展名表没有、编辑器能高亮的：按该语言的主扩展名配图标。
    assert_eq!(glyph("BUILD.bzl"), Letters("PY"));
    assert_eq!(file_kind("build.zon"), file_kind("build.zig"));
    assert_eq!(file_kind("main.tftest"), file_kind("main.tf"));
    assert_eq!(file_kind("index.php5"), file_kind("index.php"));
    assert_eq!(glyph("data.tab"), Table);
    assert_eq!(glyph("notes.mkd"), Markdown);
    // 界面文字的翻译、私钥、direnv 的脚本。
    assert_eq!(glyph("menu.ftl"), Data);
    assert_eq!(glyph("zh_CN.po"), Data);
    assert_eq!(glyph("Localizable.xcstrings"), Data);
    assert_eq!(glyph("server.key"), Lock);
    assert_eq!(glyph(".envrc"), Shell);
    assert_eq!(glyph(".env"), Key);
    assert_eq!(glyph("VERSION"), Plain);
    assert_eq!(glyph("README-zh.md"), Info);
}

#[test]
fn file_kinds_cover_each_ecosystem() {
    use FileGlyph::*;
    let glyph = |name: &str| file_kind(name).0;
    // 各生态的锁文件按整个名字认，不当成 JSON、YAML、TOML、HCL。
    for name in [
        "npm-shrinkwrap.json",
        "deno.lock",
        "pdm.lock",
        "Package.resolved",
        "pubspec.lock",
        "Manifest.toml",
        "go.work.sum",
        ".terraform.lock.hcl",
        "gradle.lockfile",
        "packages.lock.json",
    ] {
        assert_eq!(glyph(name), Lock, "{name}");
    }
    // 包的清单：整个名字或扩展名。
    for name in [
        "Package.swift",
        "pubspec.yaml",
        "mix.exs",
        "build.sbt",
        "Project.toml",
        "deno.json",
        "settings.gradle.kts",
        "requirements-dev.txt",
        "vcpkg.json",
        "App.csproj",
        "Momark.sln",
        "demo.cabal",
        "project.pbxproj",
    ] {
        assert_eq!(glyph(name), Package, "{name}");
    }
    // 构建脚本与 Makefile 同一个提示符；Bazel 的 BUILD 不当成 Python。
    for name in [
        "BUILD",
        "BUILD.bazel",
        "MODULE.bazel",
        "meson.build",
        "gradlew",
        "Makefile.am",
    ] {
        assert_eq!(glyph(name), Shell, "{name}");
    }
    assert_eq!(glyph(".tool-versions"), Config);
    assert_eq!(glyph(".python-version"), Config);
    // 各种 ignore 文件、模板、用文字写的图。
    for name in [".stylelintignore", ".vscodeignore", ".gcloudignore"] {
        assert_eq!(glyph(name), Data, "{name}");
    }
    for name in ["page.hbs", "base.html.j2", "index.pug", "Index.cshtml"] {
        assert_eq!(glyph(name), Code, "{name}");
    }
    assert_eq!(glyph("flow.mmd"), Code);
    assert_eq!(glyph("arch.drawio"), Image);
    // 其他语言、脚本、二进制和证书。
    for name in [
        "solver.f90",
        "unit.pas",
        "main.adb",
        "top.vhd",
        "player.gd",
        "app.coffee",
    ] {
        assert_eq!(glyph(name), Code, "{name}");
    }
    assert_eq!(glyph("setup.vbs"), Shell);
    assert_eq!(glyph("native.pyd"), Binary);
    assert_eq!(glyph("vault.kdbx"), Lock);
    assert_eq!(glyph("report.qmd"), Markdown);
    // 轮转的日志按编辑器的识别仍是日志。
    assert_eq!(glyph("app.log.1"), Text);
    // 锁文件按整个名字认，不当成 JSON、YAML。
    assert_eq!(glyph("pnpm-lock.yaml"), Lock);
    assert_eq!(glyph("package-lock.json"), Lock);
    assert_eq!(glyph("users.csv"), Table);
    assert_eq!(glyph("schema.sql"), Database);
    assert_eq!(glyph("main.rb"), Letters("RB"));
    // 常见语言是缩写，JSX、TSX 和 JS、TS 同一个缩写、换个颜色。
    assert_eq!(glyph("app.ts"), Letters("TS"));
    assert_eq!(glyph("App.tsx"), Letters("TS"));
    assert_ne!(file_kind("app.ts").1, file_kind("App.tsx").1);
    assert_eq!(glyph("Index.ets"), Letters("ETS"));
    assert_eq!(file_kind("Index.ets").1, file_kind("app.ts").1);
    assert_eq!(glyph("index.mjs"), Letters("JS"));
    assert_eq!(glyph("main.py"), Letters("PY"));
    assert_eq!(glyph("main.go"), Letters("GO"));
    assert_eq!(glyph("lib.rs"), Letters("RS"));
    assert_eq!(glyph("main.c"), Letters("C"));
    assert_eq!(glyph("main.cpp"), Letters("C++"));
    assert_eq!(glyph("Main.java"), Java);
    assert_eq!(glyph("App.vue"), Code);
    // `file_kind` 给出的每种记号都在 `FileGlyph::ALL` 里：目录菜单按它事先画图标。
    let samples = [
        "a.ts",
        "a.ets",
        "a.js",
        "a.py",
        "a.go",
        "a.rs",
        "a.c",
        "a.cpp",
        "a.cs",
        "a.kt",
        "a.rb",
        "a.swift",
        "a.java",
        "a.json",
        "a.yaml",
        "a.toml",
        "a.md",
        "Dockerfile",
        ".gitignore",
        "LICENSE",
        "README",
        ".env",
        "package.json",
        "a.csv",
        "a.sql",
        "a.txt",
        "a.bin",
        "a.png",
        "a.zip",
        "a.mp3",
        "a.mp4",
        "a.ttf",
        "a.lock",
        "a.sh",
        "a.vue",
        "a.xyz",
    ];
    for name in samples {
        assert!(FileGlyph::ALL.contains(&glyph(name)), "{name}");
    }
    assert_eq!(glyph("whatever.xyz"), Plain);
}

#[test]
fn project_badges_take_the_initials_and_the_given_color() {
    let light = Palette(momark_theme::MOMARK_DAY);
    let badge = light.project_badge("grok2api", 3);
    assert_eq!(badge.initials, "GR");
    assert_eq!((badge.background, badge.text), light.badges[3]);
    assert_eq!(light.project_badge("Momark-Notes", 0).initials, "MO");
    // 全角字符占两个显示列，只取一个；半角字符之后放不下全角字符时只取半角字符。
    assert_eq!(light.project_badge("中文项目", 0).initials, "中");
    assert_eq!(light.project_badge("한글", 0).initials, "한");
    assert_eq!(light.project_badge("a中文", 0).initials, "A");
    assert_eq!(light.project_badge("中a", 0).initials, "中");
    assert_eq!(light.project_badge("straße", 0).initials, "ST");
    assert_eq!(light.project_badge("ßeta", 0).initials, "SS");
    assert_eq!(light.project_badge("--", 0).initials, "W");

    // 十种颜色互不相同，深色、浅色两套配色都是如此。
    for palette in momark_theme::LIGHT_THEMES
        .iter()
        .chain(&momark_theme::DARK_THEMES)
        .map(|t| t.palette)
    {
        for (i, a) in palette.badges.iter().enumerate() {
            assert!(palette.badges[i + 1..].iter().all(|b| b.0 != a.0), "{i}");
        }
    }
}

#[test]
fn cubic_bezier_matches_endpoints_and_monotonic_s_curve() {
    let curve = CubicBezier::TAB_INDICATOR;
    assert_eq!(curve.sample(0.0), 0.0);
    assert_eq!(curve.sample(1.0), 1.0);
    assert_eq!(curve.sample(-0.2), 0.0);
    assert_eq!(curve.sample(1.5), 1.0);

    // `cubic-bezier(0.4, 0, 0.2, 1)` 是 S 型零过冲曲线：单调递增且中点超过 0.5。
    let mut prev = 0.0;
    for step in 1..=20 {
        let t = step as f32 / 20.0;
        let v = curve.sample(t);
        assert!(v >= prev && v <= 1.0, "step={step}, prev={prev}, v={v}");
        prev = v;
    }
    let mid = curve.sample(0.5);
    assert!(
        mid > 0.75 && mid < 0.85,
        "expected ~0.80 at t=0.5, got {mid}"
    );
}

#[test]
fn ui_tokens_match_momark_light_and_dark_spec_values() {
    let light = UiTokens::for_theme("momark.light", &Palette(momark_theme::MOMARK_LIGHT));
    assert!(light.is_momark);
    assert!(!light.dark);
    assert_eq!(light.colors.bg, Color::hex(0xFCFCFB));
    assert_eq!(light.colors.surface_2, Color::hex(0xFFFFFF));
    assert_eq!(light.colors.ink, Color::hex(0x242422));
    assert_eq!(light.colors.muted, Color::hex(0x65645F));
    assert_eq!(light.colors.faint, Color::hex(0x898781));
    assert_eq!(light.colors.accent, Color::hex(0x3D5A80));
    assert_eq!(light.radii.row, 8.0);
    assert_eq!(light.radii.bar, 12.0);
    assert_eq!(light.radii.popup, 11.0);
    assert_eq!(light.spacing.title_bar_h, 40.0);
    assert_eq!(light.spacing.tab_h, 36.0);
    assert_eq!(light.spacing.tab_fade, 24.0);
    assert_eq!(light.motion.tab_indicator, Duration::from_millis(300));
    assert_eq!(light.motion.ease_tab_indicator, CubicBezier::TAB_INDICATOR);

    let dark = UiTokens::for_theme("momark.dark", &Palette(momark_theme::MOMARK_DARK));
    assert!(dark.is_momark);
    assert!(dark.dark);
    assert_eq!(dark.colors.bg, Color::hex(0x151515));
    assert_eq!(dark.colors.surface_1, Color::hex(0x1A1A19));
    assert_eq!(dark.colors.surface_2, Color::hex(0x262624));
    assert_eq!(dark.colors.accent, Color::hex(0x7FA6CC));
    assert_eq!(dark.colors.selected, Color::hex(0x3D5A80).alpha(0.40));

    let momark = UiTokens::for_theme("momark.day", &Palette(momark_theme::MOMARK_DAY));
    assert!(!momark.is_momark);
    assert_eq!(momark.colors.bg, momark_theme::MOMARK_DAY.editor_bg);
    assert_eq!(momark.colors.accent, momark_theme::MOMARK_DAY.accent);
}
