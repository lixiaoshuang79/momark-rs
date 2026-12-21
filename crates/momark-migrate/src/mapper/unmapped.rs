//! 无法迁移的 1.x 偏好项的归类与取值摘要。

use super::*;

/// 为其余所有已知 1.x 未映射键与未知键给出明确分类与说明。
pub(super) fn classify_unmapped_key(key: &str) -> (UnmappedReason, &'static str) {
    match key {
        // 插件化功能（M2/M3 官方或扩展插件承载）
        "annotationEnabled" => (
            UnmappedReason::PluginFeature,
            "标注功能已规划为官方内置插件 `momark.annotations`，开关由插件管理页控制",
        ),
        "turboMode" => (
            UnmappedReason::PluginFeature,
            "极速模式（关闭右栏网页与内嵌 HTML）在原生版通过停用 `momark.browser` / `momark.html-embed` 插件实现",
        ),
        "isHtmlEnabled" => (
            UnmappedReason::PluginFeature,
            "内嵌 HTML 渲染已规划为官方插件 `momark.html-embed`，核心正文默认纯 Rust 静态转换",
        ),
        "imageUploaderEnabled" => (
            UnmappedReason::PluginFeature,
            "图床自动上传已规划为插件能力（`image.upload`），不进入核心配置",
        ),
        "imageUploaderService" => (
            UnmappedReason::PluginFeature,
            "图床服务商（PicGo / 腾讯云 COS）配置将由对应图床插件承载",
        ),
        "plantumlServer" => (
            UnmappedReason::PluginFeature,
            "PlantUML 服务端地址将由围栏图表渲染插件承载（原生版内置纯 Rust Mermaid 渲染）",
        ),
        "sequenceTheme" => (
            UnmappedReason::PluginFeature,
            "Sequence 图表手绘/简约主题为 1.x JS 图表库专属选项，原生版使用内置 Mermaid 引擎",
        ),

        // 运行态 / 界面布局状态
        "lastOpenedFolder" => (
            UnmappedReason::RuntimeState,
            "上次打开的目录属于运行态会话（`state.json`），不写入静态用户偏好 `config.json`",
        ),
        "headingRailPinned" => (
            UnmappedReason::RuntimeState,
            "左侧标题轨常驻状态属于界面布局状态，待外观外壳统一接管",
        ),
        "rightPanelRatio" => (
            UnmappedReason::RuntimeState,
            "右栏宽度比例属于窗口布局运行状态，不写入 `config.json`",
        ),
        "rightSplitRatio" => (
            UnmappedReason::RuntimeState,
            "右栏分屏文档宽度比例属于窗口布局运行状态，不写入 `config.json`",
        ),
        "sourceCodeModeEnabled" => (
            UnmappedReason::RuntimeState,
            "源码模式在原生版按文档视图实时切换（`⌘/`），无全局默认开启源码模式的配置项",
        ),
        "openedFilesInSidebar" => (
            UnmappedReason::RuntimeState,
            "原生版暂未提供在侧栏额外列出已打开文件区的布局选项",
        ),

        // 原生版暂无对应配置项
        "autoSaveDelay" => (
            UnmappedReason::UnsupportedSetting,
            "原生版延迟自动保存使用内置固定防抖间隔，暂不支持自定义毫秒数（3s/5s/10s）",
        ),
        "openFilesInNewWindow" => (
            UnmappedReason::UnsupportedSetting,
            "原生版暂不支持“总在新窗口打开文件”（仅支持 `editor.openFolderInNewWindow`）",
        ),
        "hideScrollbar" => (
            UnmappedReason::UnsupportedSetting,
            "原生版滚动条采用自动淡入淡出绘制，无永久隐藏开关",
        ),
        "wordWrapInToc" => (
            UnmappedReason::UnsupportedSetting,
            "原生版大纲面板暂不支持标题折行开关",
        ),
        "fileSortBy" => (
            UnmappedReason::UnsupportedSetting,
            "原生版文件树排序依据暂不可配置",
        ),
        "fileSortOrder" => (
            UnmappedReason::UnsupportedSetting,
            "原生版文件树升降序暂不可配置",
        ),
        "wrapCodeBlocks" => (
            UnmappedReason::UnsupportedSetting,
            "原生版 `editor.wordWrap` 仅作用于源码模式，暂无独立的 Markdown 围栏代码块自动换行开关",
        ),
        "trimUnnecessaryCodeBlockEmptyLines" => (
            UnmappedReason::UnsupportedSetting,
            "原生版以原始 Markdown `Rope` 为唯一事实源，不自动裁剪代码块首尾空行",
        ),
        "autoPairBracket" => (
            UnmappedReason::UnsupportedSetting,
            "原生版 `markdown.autoPair` 仅控制 Markdown 行内语法定界符，暂无独立括号自动配对开关",
        ),
        "autoPairQuote" => (
            UnmappedReason::UnsupportedSetting,
            "原生版暂无独立引号自动配对开关",
        ),
        "defaultEncoding" => (
            UnmappedReason::UnsupportedSetting,
            "原生版新建文档固定使用 UTF-8 编码，读取非 UTF-8 文件时自动解码，无默认编码配置项",
        ),
        "autoGuessEncoding" => (
            UnmappedReason::UnsupportedSetting,
            "原生版内置 `chardetng` 自动编码探测，始终生效且无需开关",
        ),
        "autoNormalizeLineEndings" => (
            UnmappedReason::UnsupportedSetting,
            "原生版打开既有文件保留其原始行尾风格，不支持打开时自动改写行尾",
        ),
        "textDirection" => (
            UnmappedReason::UnsupportedSetting,
            "原生版基于 `unicode-bidi` 按段落内容自动排版双向文本，无全局强制 LTR/RTL 开关",
        ),
        "hideQuickInsertHint" => (
            UnmappedReason::UnsupportedSetting,
            "原生版采用 `/` 斜杠菜单与左侧块手柄，无 Muya 空行快速插入提示文案开关",
        ),
        "hideLinkPopup" => (
            UnmappedReason::UnsupportedSetting,
            "原生版光标进入链接即原地展开源码，无悬停链接编辑浮层开关",
        ),
        "autoCheck" => (
            UnmappedReason::UnsupportedSetting,
            "原生版勾选任务项时不自动级联更新父/子任务状态，无对应配置项",
        ),
        "preferLooseListItem" => (
            UnmappedReason::UnsupportedSetting,
            "原生版保留原始 Markdown 列表的紧/松形态，不统一重写为松散列表",
        ),
        "bulletListMarker" => (
            UnmappedReason::UnsupportedSetting,
            "原生版新建列表默认使用 `-` 并延续既有列表标记，无全局无序列表符号配置",
        ),
        "orderListDelimiter" => (
            UnmappedReason::UnsupportedSetting,
            "原生版有序列表默认使用 `.`，无 `.` / `)` 分隔符偏好配置",
        ),
        "preferHeadingStyle" => (
            UnmappedReason::UnsupportedSetting,
            "原生版统一使用 ATX 标题（`#`）并屏蔽 Setext 畸变（契约 B-10），不支持 Setext 偏好",
        ),
        "listIndentation" => (
            UnmappedReason::UnsupportedSetting,
            "原生版列表缩进按 CommonMark 上一项内容列对齐，无固定 1–4 空格 / DFM / Tab 选项",
        ),
        "frontmatterType" => (
            UnmappedReason::UnsupportedSetting,
            "原生版仅原生支持 YAML Frontmatter（`---`），不支持 TOML（`+`）或 JSON（`;`/`{`）属性头",
        ),
        "superSubScript" => (
            UnmappedReason::UnsupportedSetting,
            "原生版暂不支持 Pandoc `^sup^`/`~sub~` 上下标语法开关（支持原生 HTML `<sup>`/`<sub>`）",
        ),
        "footnote" => (
            UnmappedReason::UnsupportedSetting,
            "原生版暂未提供独立的脚注扩展开关",
        ),
        "isGitlabCompatibilityEnabled" => (
            UnmappedReason::UnsupportedSetting,
            "原生版暂无 GitLab 兼容语法开关",
        ),
        "customCss" => (
            UnmappedReason::UnsupportedSetting,
            "原生版为纯 Rust CPU 光栅化渲染（无 CSS 引擎），自定义外观需通过 `theme.toml` 主题包配置",
        ),
        "spellcheckerEnabled" | "spellcheckerNoUnderline" | "spellcheckerLanguage" => (
            UnmappedReason::UnsupportedSetting,
            "原生版暂未内置拼写检查器",
        ),
        "imageRelativeDirectoryBase" => (
            UnmappedReason::UnsupportedSetting,
            "原生版 `markdown.imageFolder` 固定相对于当前文档所在目录（等同 `file`），不支持相对工作区根目录（`folder`）",
        ),
        "imageInsertBehavior" => (
            UnmappedReason::UnsupportedSetting,
            "1.x 预留占位字段（`render`/`viewer`），原生版插入图片后直接内联渲染",
        ),
        "searchMaxFileSize" => (
            UnmappedReason::UnsupportedSetting,
            "原生版全局搜索暂未开放最大单文件体积阈值配置",
        ),
        "searchIncludeHidden" => (
            UnmappedReason::UnsupportedSetting,
            "原生版全局搜索暂未提供包含隐藏文件与目录的独立开关",
        ),
        "searchNoIgnore" => (
            UnmappedReason::UnsupportedSetting,
            "原生版全局搜索默认遵循 `.gitignore` / `.ignore`，暂未提供关闭忽略规则的开关",
        ),
        "searchFollowSymlinks" => (
            UnmappedReason::UnsupportedSetting,
            "原生版全局搜索暂未提供跟随符号链接开关",
        ),
        "watcherUsePolling" => (
            UnmappedReason::UnsupportedSetting,
            "原生版文件监听直接使用系统原生事件（macOS FSEvents），暂无轮询监听开关",
        ),

        _ => (
            UnmappedReason::UnknownKey,
            "未在墨记 1.x 偏好定义中出现（可能是历史遗留或扩展写入的键），已跳过",
        ),
    }
}

/// 将任意 JSON 值格式化为简短可读的摘要。
pub(super) fn summarize_value(value: &Value) -> String {
    match value {
        Value::Null => "null".to_owned(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        Value::String(s) => {
            if s.len() > 64 {
                let mut end = 64;
                while !s.is_char_boundary(end) {
                    end -= 1;
                }
                format!("{}…", &s[..end])
            } else {
                s.clone()
            }
        }
        Value::Array(arr) => format!("[{} 项]", arr.len()),
        Value::Object(map) => format!("{{{} 键}}", map.len()),
    }
}
