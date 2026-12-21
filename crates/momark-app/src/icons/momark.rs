//! 1.x 原型图标（`moSymbols.ts`），按原 SVG 数据原样绘制（见 [`super::svg_icon`]）。

use super::{Shape, SvgIcon};

macro_rules! icon {
    ($name:ident, $w:expr, [$($shape:expr),* $(,)?]) => {
        pub const $name: SvgIcon = SvgIcon { stroke_width: $w, shapes: &[$($shape),*] };
    };
}

use Shape::{Circle, Dot, Path, Rect};

icon!(
    GEAR,
    1.4,
    [
        Circle(8.0, 8.0, 2.1),
        Path(
            "M8 1.5v1.9M8 12.6v1.9M1.5 8h1.9M12.6 8h1.9M3.4 3.4l1.3 1.3M11.3 11.3l1.4 1.4M12.6 3.4l-1.3 1.3M4.7 11.3l-1.4 1.4"
        ),
    ]
);
icon!(PLUS, 1.6, [Path("M8 3v10M3 8h10")]);
icon!(
    FOLDER,
    1.4,
    [Path(
        "M1.5 4.3c0-.6.5-1.1 1.1-1.1h3.2l1.5 1.5h7.2c.6 0 1.1.5 1.1 1.1v7.9c0 .6-.5 1.1-1.1 1.1H2.6c-.6 0-1.1-.5-1.1-1.1z"
    )]
);
icon!(
    SAVE,
    1.4,
    [
        Path("M8 2v7.2"),
        Path("M4.6 6.4 8 9.8l3.4-3.4"),
        Path("M2.5 12.8h11")
    ]
);
icon!(
    EXPORT,
    1.4,
    [
        Path("M8 9.2V2"),
        Path("M4.6 5.4 8 2l3.4 3.4"),
        Path("M2.5 12.8h11")
    ]
);
icon!(X, 1.4, [Path("m3.5 3.5 9 9M12.5 3.5l-9 9")]);
icon!(
    UNDO,
    1.4,
    [Path("M3 8a5 5 0 1 0 1.5-3.5"), Path("M3 2v2.8h2.8")]
);
icon!(
    REDO,
    1.4,
    [Path("M13 8a5 5 0 1 1-1.5-3.5"), Path("M13 2v2.8h-2.8")]
);
icon!(
    SEARCH,
    1.4,
    [Circle(7.0, 7.0, 4.2), Path("m10.4 10.4 2.9 2.9")]
);
icon!(
    FOCUS,
    1.4,
    [
        Circle(8.0, 8.0, 4.6),
        Path("M8 1v1.8M8 13.2V15M1 8h1.8M13.2 8H15"),
        Dot(8.0, 8.0, 1.0),
    ]
);
icon!(
    HASH,
    1.4,
    [Path(
        "M6 1.5 4.4 14.5M11.6 1.5 10 14.5M2.4 6h11.2M1.6 10h11.2"
    )]
);
icon!(
    PANEL,
    1.35,
    [
        Rect(1.8, 2.3, 12.4, 11.4, 2.4),
        Path("M10.2 2.3v11.4"),
        Path("m6.1 5.4 2.4 2.6-2.4 2.6"),
    ]
);
icon!(
    SUN,
    1.4,
    [
        Circle(8.0, 8.0, 3.0),
        Path(
            "M8 1.2v1.6M8 13.2v1.6M1.2 8h1.6M13.2 8h1.6M3.2 3.2l1.1 1.1M11.6 11.6l1.2 1.2M12.8 3.2l-1.1 1.1M4.4 11.6 3.2 12.8"
        ),
    ]
);
icon!(
    ABC,
    1.4,
    [Path("M3.2 12.8 5.6 4h1.2l2.4 8.8"), Path("M4.4 9.6h3.4")]
);
icon!(
    BOLD,
    1.4,
    [
        Path("M5.2 12.6V3.4h3a2.5 2.5 0 0 1 0 5"),
        Path("M5.2 8.4h3.5a2.6 2.6 0 0 1 0 5.2")
    ]
);
icon!(
    ITALIC,
    1.4,
    [Path("M10.6 3 5.4 13"), Path("M6.7 3h4.3M5 13h4.3")]
);
icon!(
    QUOTE,
    1.4,
    [
        Path("M3 4.6h2.6v2.7c0 1.5-.9 2.6-2.5 2.7"),
        Path("M9.6 4.6h2.6v2.7c0 1.5-.9 2.6-2.5 2.7"),
    ]
);
icon!(
    LINK,
    1.4,
    [
        Path(
            "M11.7 3.2a2.6 2.6 0 0 1 3.7 0l-.1-.1a2.6 2.6 0 0 1 0 3.7l-1.6 1.6a2.6 2.6 0 0 1-3.7 0"
        ),
        Path("M4.3 12.8a2.6 2.6 0 0 1-3.7-.1l.1.1a2.6 2.6 0 0 1 0-3.7l1.6-1.6a2.6 2.6 0 0 1 3.7 0"),
        Path("m7 6 6.4 6.4"),
    ]
);
icon!(
    TABLE,
    1.4,
    [
        Rect(2.0, 2.5, 12.0, 11.0, 1.2),
        Path("M2 6.5h12M2 10.5h12M6 2.5v11M10 2.5v11")
    ]
);
icon!(
    CODE,
    1.4,
    [
        Path("m6.5 4.5-3.5 3.5 3.5 3.5"),
        Path("m9.5 4.5 3.5 3.5-3.5 3.5")
    ]
);
icon!(
    IMAGE,
    1.4,
    [
        Rect(2.0, 3.0, 12.0, 10.0, 2.0),
        Circle(5.8, 6.2, 1.1),
        Path("m2.8 12 3.6-4 2.8 3 1.5-1.9 2.5 2.9"),
    ]
);
icon!(
    GRAPH,
    1.4,
    [
        Path("M2 13.5h12"),
        Path("M3.5 13V8.5h2.6v4.5M7.1 13V4.5h2.6V13M10.8 13V6.5h2.6V13")
    ]
);
