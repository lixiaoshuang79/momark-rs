use super::{Flow, HashMap};
/// 单个节点或连线从样式语句解析出的绘制属性。颜色为 `0xRRGGBB`；`None` 表示源码没有给出，
/// 由绘制方沿用主题默认值。
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Paint {
    /// 填充色（`fill`）。
    pub fill: Option<u32>,
    /// 边框或连线的颜色（`stroke`）。
    pub stroke: Option<u32>,
    /// 文字颜色（`color`）。
    pub color: Option<u32>,
    /// 边框或连线的宽度（`stroke-width`，单位为像素）。
    pub width: Option<f32>,
}

/// 流程图各节点、各连线解析后的样式。
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FlowStyles {
    nodes: HashMap<String, Paint>,
    edges: HashMap<usize, Paint>,
}

impl FlowStyles {
    /// 节点 `id` 的样式；没有样式语句作用到它时各项均为 `None`。
    pub fn node(&self, id: &str) -> Paint {
        self.nodes.get(id).copied().unwrap_or_default()
    }

    /// 第 `index` 条连线（按 [`Flow::edges`] 的先后）的样式；没有时各项均为 `None`。
    pub fn edge(&self, index: usize) -> Paint {
        self.edges.get(&index).copied().unwrap_or_default()
    }
}

/// 解析一个 CSS 颜色值为 `0xRRGGBB`：`#rgb`、`#rgba`、`#rrggbb`、`#rrggbbaa`、
/// `rgb(...)`、`rgba(...)`（逗号或空格分隔、支持百分比）以及常见命名色。
/// `none`、`transparent` 或无法识别的值返回 `None`。
pub fn parse_color(s: &str) -> Option<u32> {
    let s = s.trim();
    if s.is_empty() || s.len() > 64 {
        return None;
    }
    if let Some(hex) = s.strip_prefix('#') {
        if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        return match hex.len() {
            3 | 4 => {
                let mut out = 0u32;
                for i in 0..3 {
                    let v = u32::from_str_radix(&hex[i..i + 1], 16).ok()? * 0x11;
                    out = (out << 8) | v;
                }
                Some(out)
            }
            6 | 8 => u32::from_str_radix(&hex[..6], 16).ok(),
            _ => None,
        };
    }
    let lower = s.to_ascii_lowercase();
    if let Some(rest) = lower
        .strip_prefix("rgb(")
        .or_else(|| lower.strip_prefix("rgba("))
    {
        let inner = rest.strip_suffix(')')?;
        let parts: Vec<&str> = if inner.contains(',') {
            inner.split(',').map(str::trim).collect()
        } else {
            inner
                .split(|c: char| c.is_whitespace() || c == '/')
                .filter(|t| !t.is_empty())
                .collect()
        };
        if parts.len() < 3 || parts.len() > 4 {
            return None;
        }
        let mut out = 0u32;
        for part in &parts[..3] {
            let v = if let Some(p) = part.strip_suffix('%') {
                let p: f32 = p.trim().parse().ok()?;
                if !(0.0..=100.0).contains(&p) {
                    return None;
                }
                (p / 100.0 * 255.0).round() as u32
            } else {
                let n: u32 = part.parse().ok()?;
                if n > 255 {
                    return None;
                }
                n
            };
            out = (out << 8) | v;
        }
        return Some(out);
    }
    named_color(&lower)
}

/// CSS 常见命名色。
fn named_color(name: &str) -> Option<u32> {
    Some(match name {
        "black" => 0x000000,
        "white" => 0xffffff,
        "red" => 0xff0000,
        "green" => 0x008000,
        "blue" => 0x0000ff,
        "yellow" => 0xffff00,
        "orange" => 0xffa500,
        "purple" => 0x800080,
        "pink" => 0xffc0cb,
        "gray" | "grey" => 0x808080,
        "cyan" | "aqua" => 0x00ffff,
        "magenta" | "fuchsia" => 0xff00ff,
        "brown" => 0xa52a2a,
        "navy" => 0x000080,
        "teal" => 0x008080,
        "lime" => 0x00ff00,
        "olive" => 0x808000,
        "maroon" => 0x800000,
        "silver" => 0xc0c0c0,
        "gold" => 0xffd700,
        "indigo" => 0x4b0082,
        "violet" => 0xee82ee,
        "coral" => 0xff7f50,
        "salmon" => 0xfa8072,
        "tomato" => 0xff6347,
        "crimson" => 0xdc143c,
        "khaki" => 0xf0e68c,
        "beige" => 0xf5f5dc,
        "ivory" => 0xfffff0,
        "lavender" => 0xe6e6fa,
        "plum" => 0xdda0dd,
        "turquoise" => 0x40e0d0,
        "skyblue" => 0x87ceeb,
        "lightblue" => 0xadd8e6,
        "lightgreen" => 0x90ee90,
        "darkblue" => 0x00008b,
        "darkgreen" => 0x006400,
        "darkgray" | "darkgrey" => 0xa9a9a9,
        "lightgray" | "lightgrey" => 0xd3d3d3,
        "steelblue" => 0x4682b4,
        "slategray" | "slategrey" => 0x708090,
        "royalblue" => 0x4169e1,
        "seagreen" => 0x2e8b57,
        "firebrick" => 0xb22222,
        "chocolate" => 0xd2691e,
        "tan" => 0xd2b48c,
        "wheat" => 0xf5deb3,
        "rebeccapurple" => 0x663399,
        "whitesmoke" => 0xf5f5f5,
        _ => return None,
    })
}

/// 样式语句总数上限，超出的忽略。
const MAX_STYLE_STATEMENTS: usize = 512;
/// 单条样式声明里属性个数的上限。
const MAX_STYLE_DECLS: usize = 16;
/// 单个颜色或宽度文本的长度上限。
const MAX_STYLE_VALUE: usize = 64;
/// `stroke-width` 的上限（像素）。
const MAX_STROKE_WIDTH: f32 = 64.0;
/// 一条 `class` 语句里目标节点的上限。
const MAX_CLASS_TARGETS: usize = 256;
/// 一条 `linkStyle` 语句里连线序号的上限。
const MAX_LINK_TARGETS: usize = 256;
/// 单个节点上 `:::类名` 链的类名上限。
pub(super) const MAX_INLINE_CLASSES: usize = 16;

/// 收集 `classDef`、`class`、`style`、`linkStyle` 语句，解析结束时汇总成 [`FlowStyles`]。
/// 优先级从低到高：`classDef default` → `class` 与 `:::`（按出现顺序）→ `style`；
/// 连线为 `linkStyle default` → 按序号的 `linkStyle`（按出现顺序）。
#[derive(Default)]
pub(super) struct StyleSheet {
    class_defs: HashMap<String, Paint>,
    assigns: Vec<(Vec<String>, Vec<String>)>,
    direct: Vec<(String, Paint)>,
    link_default: Paint,
    link: Vec<(Vec<usize>, Paint)>,
    count: usize,
}

/// 解析一条样式语句；不是样式语句时返回 `false`。
pub(super) fn style_statement(sheet: &mut StyleSheet, s: &str) -> bool {
    let s = s.trim();
    let (word, rest) = match s.split_once(char::is_whitespace) {
        Some((w, r)) => (w, r.trim()),
        None => (s, ""),
    };
    match word {
        "classDef" => sheet.class_def(rest),
        "class" => sheet.class_assign(rest),
        "style" => sheet.style(rest),
        "linkStyle" => sheet.link_style(rest),
        _ => return false,
    }
    true
}

/// 合法的标识符：非空、不超过 64 字符、只含字母数字和 `_ - .`。
fn valid_name(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
}

/// 按逗号拆出合法名字，最多 `limit` 个。
fn split_names(s: &str, limit: usize) -> Vec<String> {
    s.split(',')
        .map(str::trim)
        .filter(|n| valid_name(n))
        .take(limit)
        .map(str::to_owned)
        .collect()
}

impl StyleSheet {
    /// `classDef 类名 声明`。
    fn class_def(&mut self, rest: &str) {
        if self.count >= MAX_STYLE_STATEMENTS {
            return;
        }
        let Some((name, decl)) = rest.split_once(char::is_whitespace) else {
            return;
        };
        let name = name.trim();
        if !valid_name(name) {
            return;
        }
        self.count += 1;
        let paint = parse_paint(decl);
        self.class_defs.insert(name.to_owned(), paint);
    }

    /// `class 目标1,目标2 类名1,类名2`。
    fn class_assign(&mut self, rest: &str) {
        if self.count >= MAX_STYLE_STATEMENTS {
            return;
        }
        let Some((targets, classes)) = rest.split_once(char::is_whitespace) else {
            return;
        };
        let targets = split_names(targets, MAX_CLASS_TARGETS);
        let classes = split_names(classes, MAX_INLINE_CLASSES);
        if targets.is_empty() || classes.is_empty() {
            return;
        }
        self.count += 1;
        self.assigns.push((targets, classes));
    }

    /// 节点上的 `:::类名1,类名2`。
    pub(super) fn assign_inline(&mut self, id: &str, classes: Vec<String>) {
        if self.count >= MAX_STYLE_STATEMENTS {
            return;
        }
        self.count += 1;
        self.assigns.push((vec![id.to_owned()], classes));
    }

    /// `style 节点 声明`。
    fn style(&mut self, rest: &str) {
        if self.count >= MAX_STYLE_STATEMENTS {
            return;
        }
        let Some((target, decl)) = rest.split_once(char::is_whitespace) else {
            return;
        };
        let target = target.trim();
        if target.is_empty() || target.len() > 128 {
            return;
        }
        self.count += 1;
        self.direct.push((target.to_owned(), parse_paint(decl)));
    }

    /// `linkStyle default 声明` 或 `linkStyle 0,2 声明`。
    fn link_style(&mut self, rest: &str) {
        if self.count >= MAX_STYLE_STATEMENTS {
            return;
        }
        let Some((target, decl)) = rest.split_once(char::is_whitespace) else {
            return;
        };
        let target = target.trim();
        let paint = parse_paint(decl);
        if target == "default" {
            self.count += 1;
            merge_paint(&mut self.link_default, paint);
            return;
        }
        let indices: Vec<usize> = target
            .split(',')
            .filter_map(|t| t.trim().parse::<usize>().ok())
            .take(MAX_LINK_TARGETS)
            .collect();
        if indices.is_empty() {
            return;
        }
        self.count += 1;
        self.link.push((indices, paint));
    }

    /// 按图里的节点与连线汇总样式。
    pub(super) fn build(&self, flow: &Flow) -> FlowStyles {
        let mut out = FlowStyles::default();
        if self.count == 0 {
            return out;
        }
        let base = self.class_defs.get("default").copied().unwrap_or_default();
        let mut nodes: HashMap<&str, Paint> =
            flow.nodes.iter().map(|n| (n.id.as_str(), base)).collect();
        for (targets, classes) in &self.assigns {
            for t in targets {
                if let Some(p) = nodes.get_mut(t.as_str()) {
                    for c in classes {
                        if let Some(cp) = self.class_defs.get(c) {
                            merge_paint(p, *cp);
                        }
                    }
                }
            }
        }
        for (id, p) in &self.direct {
            if let Some(np) = nodes.get_mut(id.as_str()) {
                merge_paint(np, *p);
            }
        }
        for (id, p) in nodes {
            out.nodes.insert(id.to_owned(), p);
        }
        for i in 0..flow.edges.len() {
            out.edges.insert(i, self.link_default);
        }
        for (indices, p) in &self.link {
            for &i in indices {
                if let Some(ep) = out.edges.get_mut(&i) {
                    merge_paint(ep, *p);
                }
            }
        }
        out
    }
}

/// 把后一层样式合并进前一层：后一层给出的属性覆盖前一层，没给的保持。
fn merge_paint(base: &mut Paint, over: Paint) {
    if over.fill.is_some() {
        base.fill = over.fill;
    }
    if over.stroke.is_some() {
        base.stroke = over.stroke;
    }
    if over.color.is_some() {
        base.color = over.color;
    }
    if over.width.is_some() {
        base.width = over.width;
    }
}

/// 解析 `fill:#f9f,stroke:#333,stroke-width:2px,color:#fff` 这类声明串。
fn parse_paint(decl: &str) -> Paint {
    let mut paint = Paint::default();
    for item in split_decls(decl).into_iter().take(MAX_STYLE_DECLS) {
        let Some((key, value)) = item.split_once(':') else {
            continue;
        };
        let key = key.trim().to_ascii_lowercase();
        let value = value.trim();
        let value = value
            .strip_suffix("!important")
            .map(str::trim)
            .unwrap_or(value);
        if value.len() > MAX_STYLE_VALUE {
            continue;
        }
        match key.as_str() {
            "fill" => {
                if let Some(c) = parse_color(value) {
                    paint.fill = Some(c);
                }
            }
            "stroke" => {
                if let Some(c) = parse_color(value) {
                    paint.stroke = Some(c);
                }
            }
            "color" => {
                if let Some(c) = parse_color(value) {
                    paint.color = Some(c);
                }
            }
            "stroke-width" => {
                if let Some(w) = parse_width(value) {
                    paint.width = Some(w);
                }
            }
            _ => {}
        }
    }
    paint
}

/// 按逗号拆声明，括号里的逗号（如 `rgb(1, 2, 3)`）不拆。
fn split_decls(decl: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut depth = 0usize;
    let mut start = 0usize;
    for (i, c) in decl.char_indices() {
        match c {
            '(' => depth = depth.saturating_add(1),
            ')' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                let piece = decl[start..i].trim();
                if !piece.is_empty() {
                    out.push(piece);
                    if out.len() == MAX_STYLE_DECLS {
                        return out;
                    }
                }
                start = i + 1;
            }
            _ => {}
        }
    }
    let piece = decl[start..].trim();
    if !piece.is_empty() {
        out.push(piece);
    }
    out
}

/// 解析 `stroke-width`：允许 `px` 后缀；非正数、非有限值或异常大的值被拒绝或钳制。
fn parse_width(value: &str) -> Option<f32> {
    let v = value.trim();
    let v = v.strip_suffix("px").map(str::trim).unwrap_or(v);
    let w: f32 = v.parse().ok()?;
    if !w.is_finite() || w <= 0.0 {
        return None;
    }
    Some(w.min(MAX_STROKE_WIDTH))
}
