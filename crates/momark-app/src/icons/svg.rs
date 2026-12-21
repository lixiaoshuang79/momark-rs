//! 1.x 线条图标（`moSymbols.ts` 中 16×16 `viewBox` 的 `<symbol>`）的原样绘制。
//!
//! 只支持这些图标用到的子集：`path` 的 `M L H V A C S Q Z`（含小写相对形式）、`circle`、
//! `rect`（含圆角 `rx`）。曲线和圆弧折成短线段后交给 [`Frame::stroke`] 描边；实心小圆点
//! （`fill="currentColor"`）画成实心圆。

use super::*;

/// 一个 1.x 图标：各图形元素与笔宽（`viewBox` 单位）。
#[derive(Debug, Clone, Copy)]
pub struct SvgIcon {
    /// 笔宽（`viewBox` 单位，`viewBox` 为 16×16）。
    pub stroke_width: f32,
    /// 图形元素。
    pub shapes: &'static [Shape],
}

/// 图标中的一个图形元素（坐标为 `viewBox` 单位）。
#[derive(Debug, Clone, Copy)]
pub enum Shape {
    /// `<path d="…">`。
    Path(&'static str),
    /// `<circle cx cy r>`，描边。
    Circle(f32, f32, f32),
    /// `<circle … fill="currentColor" stroke="none">`，实心圆点。
    Dot(f32, f32, f32),
    /// `<rect x y width height rx>`，描边。
    Rect(f32, f32, f32, f32, f32),
}

/// 以 `(x, y)` 为左上角、边长 `size` 绘制图标 `icon`（`viewBox` 16×16 按比例缩放）。
pub fn svg_icon(
    frame: &mut Frame<'_>,
    icon: &SvgIcon,
    (x, y): (f32, f32),
    size: f32,
    color: Color,
    clip: Rect,
) {
    let k = size / 16.0;
    let map = |px: f32, py: f32| (x + px * k, y + py * k);
    let mut strokes: Vec<Stroke> = Vec::new();
    for shape in icon.shapes {
        match *shape {
            Shape::Path(d) => {
                for poly in flatten(d) {
                    for w in poly.windows(2) {
                        let (a, b) = (map(w[0].0, w[0].1), map(w[1].0, w[1].1));
                        strokes.push(Stroke::Line(a.0, a.1, b.0, b.1));
                    }
                }
            }
            Shape::Circle(cx, cy, r) => {
                let c = map(cx, cy);
                strokes.push(Stroke::Circle(c.0, c.1, r * k));
            }
            Shape::Dot(cx, cy, r) => {
                let c = map(cx, cy);
                let r = r * k;
                frame.rect_clipped(
                    Rect::new(c.0 - r, c.1 - r, 2.0 * r, 2.0 * r),
                    color,
                    r,
                    clip,
                );
            }
            Shape::Rect(rx0, ry0, w, h, r) => {
                let d = rounded_rect_path(rx0, ry0, w, h, r);
                for poly in flatten(&d) {
                    for seg in poly.windows(2) {
                        let (a, b) = (map(seg[0].0, seg[0].1), map(seg[1].0, seg[1].1));
                        strokes.push(Stroke::Line(a.0, a.1, b.0, b.1));
                    }
                }
            }
        }
    }
    if !strokes.is_empty() {
        frame.stroke(&strokes, icon.stroke_width * k, color, clip);
    }
}

/// 圆角矩形写成路径。
fn rounded_rect_path(x: f32, y: f32, w: f32, h: f32, r: f32) -> String {
    let r = r.min(w / 2.0).min(h / 2.0);
    if r <= 0.0 {
        return format!("M{x} {y}h{w}v{h}h{}z", -w);
    }
    format!(
        "M{} {y}H{}A{r} {r} 0 0 1 {} {}V{}A{r} {r} 0 0 1 {} {}H{}A{r} {r} 0 0 1 {x} {}V{}A{r} {r} 0 0 1 {} {y}Z",
        x + r,
        x + w - r,
        x + w,
        y + r,
        y + h - r,
        x + w - r,
        y + h,
        x + r,
        y + h - r,
        y + r,
        x + r,
    )
}

/// 路径数据的词法单元读取器。
struct Tokens<'a> {
    s: &'a [u8],
    i: usize,
}

impl Tokens<'_> {
    fn skip(&mut self) {
        while self.i < self.s.len()
            && (self.s[self.i].is_ascii_whitespace() || self.s[self.i] == b',')
        {
            self.i += 1;
        }
    }

    /// 下一个是命令字母时取出它。
    fn command(&mut self) -> Option<u8> {
        self.skip();
        let c = *self.s.get(self.i)?;
        if c.is_ascii_alphabetic() {
            self.i += 1;
            Some(c)
        } else {
            None
        }
    }

    /// 下一个是数字时取出它。
    fn number(&mut self) -> Option<f32> {
        self.skip();
        let start = self.i;
        let s = self.s;
        let mut i = self.i;
        if i < s.len() && (s[i] == b'-' || s[i] == b'+') {
            i += 1;
        }
        let mut dot = false;
        let mut digits = false;
        while i < s.len() {
            match s[i] {
                b'0'..=b'9' => digits = true,
                b'.' if !dot => dot = true,
                b'e' | b'E' if digits => {
                    i += 1;
                    if i < s.len() && (s[i] == b'-' || s[i] == b'+') {
                        i += 1;
                    }
                    while i < s.len() && s[i].is_ascii_digit() {
                        i += 1;
                    }
                    break;
                }
                _ => break,
            }
            i += 1;
        }
        if !digits {
            return None;
        }
        self.i = i;
        std::str::from_utf8(&s[start..i]).ok()?.parse().ok()
    }

    /// 圆弧的标志位：可以紧挨着写（`0 01` 写成 `001`）。
    fn flag(&mut self) -> Option<bool> {
        self.skip();
        let c = *self.s.get(self.i)?;
        if c == b'0' || c == b'1' {
            self.i += 1;
            Some(c == b'1')
        } else {
            None
        }
    }
}

/// 把路径数据 `d` 折成若干条折线（`viewBox` 坐标）。
pub(crate) fn flatten(d: &str) -> Vec<Vec<(f32, f32)>> {
    let mut out: Vec<Vec<(f32, f32)>> = Vec::new();
    let mut t = Tokens {
        s: d.as_bytes(),
        i: 0,
    };
    let (mut cur, mut start) = ((0.0f32, 0.0f32), (0.0f32, 0.0f32));
    let mut last_ctrl: Option<(f32, f32)> = None;
    let mut cmd = b'M';
    loop {
        if let Some(c) = t.command() {
            cmd = c;
        } else if t.i >= t.s.len() {
            break;
        }
        let rel = cmd.is_ascii_lowercase();
        let base = if rel { cur } else { (0.0, 0.0) };
        match cmd.to_ascii_uppercase() {
            b'M' => {
                let (Some(x), Some(y)) = (t.number(), t.number()) else {
                    break;
                };
                cur = (base.0 + x, base.1 + y);
                start = cur;
                out.push(vec![cur]);
                // M 之后的坐标对按 L 处理。
                cmd = if rel { b'l' } else { b'L' };
                last_ctrl = None;
            }
            b'L' => {
                let (Some(x), Some(y)) = (t.number(), t.number()) else {
                    break;
                };
                cur = (base.0 + x, base.1 + y);
                push(&mut out, cur);
                last_ctrl = None;
            }
            b'H' => {
                let Some(x) = t.number() else { break };
                cur.0 = if rel { cur.0 + x } else { x };
                push(&mut out, cur);
                last_ctrl = None;
            }
            b'V' => {
                let Some(y) = t.number() else { break };
                cur.1 = if rel { cur.1 + y } else { y };
                push(&mut out, cur);
                last_ctrl = None;
            }
            b'C' => {
                let mut v = [0.0f32; 6];
                for slot in &mut v {
                    let Some(n) = t.number() else { return out };
                    *slot = n;
                }
                let c1 = (base.0 + v[0], base.1 + v[1]);
                let c2 = (base.0 + v[2], base.1 + v[3]);
                let end = (base.0 + v[4], base.1 + v[5]);
                cubic(&mut out, cur, c1, c2, end);
                last_ctrl = Some(c2);
                cur = end;
            }
            b'S' => {
                let mut v = [0.0f32; 4];
                for slot in &mut v {
                    let Some(n) = t.number() else { return out };
                    *slot = n;
                }
                let c1 = last_ctrl.map_or(cur, |c| (2.0 * cur.0 - c.0, 2.0 * cur.1 - c.1));
                let c2 = (base.0 + v[0], base.1 + v[1]);
                let end = (base.0 + v[2], base.1 + v[3]);
                cubic(&mut out, cur, c1, c2, end);
                last_ctrl = Some(c2);
                cur = end;
            }
            b'Q' => {
                let mut v = [0.0f32; 4];
                for slot in &mut v {
                    let Some(n) = t.number() else { return out };
                    *slot = n;
                }
                let q = (base.0 + v[0], base.1 + v[1]);
                let end = (base.0 + v[2], base.1 + v[3]);
                let c1 = (
                    cur.0 + 2.0 / 3.0 * (q.0 - cur.0),
                    cur.1 + 2.0 / 3.0 * (q.1 - cur.1),
                );
                let c2 = (
                    end.0 + 2.0 / 3.0 * (q.0 - end.0),
                    end.1 + 2.0 / 3.0 * (q.1 - end.1),
                );
                cubic(&mut out, cur, c1, c2, end);
                last_ctrl = None;
                cur = end;
            }
            b'A' => {
                let (Some(rx), Some(ry), Some(rot)) = (t.number(), t.number(), t.number()) else {
                    break;
                };
                let (Some(large), Some(sweep)) = (t.flag(), t.flag()) else {
                    break;
                };
                let (Some(x), Some(y)) = (t.number(), t.number()) else {
                    break;
                };
                let end = (base.0 + x, base.1 + y);
                arc(&mut out, cur, (rx, ry), rot, large, sweep, end);
                cur = end;
                last_ctrl = None;
            }
            b'Z' => {
                cur = start;
                push(&mut out, cur);
                last_ctrl = None;
                // Z 之后必须跟新的命令字母；直接跟坐标不合法，交给下面的分支结束解析。
                cmd = 0;
            }
            _ => break,
        }
    }
    out
}

fn push(out: &mut Vec<Vec<(f32, f32)>>, p: (f32, f32)) {
    match out.last_mut() {
        Some(poly) => poly.push(p),
        None => out.push(vec![p]),
    }
}

/// 三次贝塞尔曲线折成 12 段。
fn cubic(
    out: &mut Vec<Vec<(f32, f32)>>,
    p0: (f32, f32),
    p1: (f32, f32),
    p2: (f32, f32),
    p3: (f32, f32),
) {
    const N: usize = 12;
    for i in 1..=N {
        let t = i as f32 / N as f32;
        let u = 1.0 - t;
        let (a, b, c, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
        push(
            out,
            (
                a * p0.0 + b * p1.0 + c * p2.0 + d * p3.0,
                a * p0.1 + b * p1.1 + c * p2.1 + d * p3.1,
            ),
        );
    }
}

/// SVG 椭圆弧（端点参数化）折成线段，算法见 SVG 规范附录 F.6.5。
fn arc(
    out: &mut Vec<Vec<(f32, f32)>>,
    p0: (f32, f32),
    (rx, ry): (f32, f32),
    rotation: f32,
    large: bool,
    sweep: bool,
    p1: (f32, f32),
) {
    let (mut rx, mut ry) = (rx.abs(), ry.abs());
    if rx == 0.0 || ry == 0.0 || (p0.0 - p1.0).abs() + (p0.1 - p1.1).abs() < 1e-6 {
        push(out, p1);
        return;
    }
    let phi = rotation.to_radians();
    let (sin, cos) = phi.sin_cos();
    let dx = (p0.0 - p1.0) / 2.0;
    let dy = (p0.1 - p1.1) / 2.0;
    let x1 = cos * dx + sin * dy;
    let y1 = -sin * dx + cos * dy;
    let lambda = (x1 * x1) / (rx * rx) + (y1 * y1) / (ry * ry);
    if lambda > 1.0 {
        let s = lambda.sqrt();
        rx *= s;
        ry *= s;
    }
    let num = (rx * rx * ry * ry - rx * rx * y1 * y1 - ry * ry * x1 * x1).max(0.0);
    let den = rx * rx * y1 * y1 + ry * ry * x1 * x1;
    let mut coef = if den > 0.0 { (num / den).sqrt() } else { 0.0 };
    if large == sweep {
        coef = -coef;
    }
    let cx1 = coef * rx * y1 / ry;
    let cy1 = -coef * ry * x1 / rx;
    let cx = cos * cx1 - sin * cy1 + (p0.0 + p1.0) / 2.0;
    let cy = sin * cx1 + cos * cy1 + (p0.1 + p1.1) / 2.0;
    let angle = |ux: f32, uy: f32, vx: f32, vy: f32| (ux * vy - uy * vx).atan2(ux * vx + uy * vy);
    let ux = (x1 - cx1) / rx;
    let uy = (y1 - cy1) / ry;
    let vx = (-x1 - cx1) / rx;
    let vy = (-y1 - cy1) / ry;
    let theta1 = angle(1.0, 0.0, ux, uy);
    let mut delta = angle(ux, uy, vx, vy);
    if !sweep && delta > 0.0 {
        delta -= std::f32::consts::TAU;
    } else if sweep && delta < 0.0 {
        delta += std::f32::consts::TAU;
    }
    let n = ((delta.abs() / (std::f32::consts::PI / 12.0)).ceil() as usize).max(2);
    for i in 1..=n {
        let th = theta1 + delta * i as f32 / n as f32;
        let (s, c) = th.sin_cos();
        let x = cos * rx * c - sin * ry * s + cx;
        let y = sin * rx * c + cos * ry * s + cy;
        push(out, (x, y));
    }
}

#[cfg(test)]
mod tests {
    use super::flatten;

    #[test]
    fn parses_compact_numbers_and_relative_commands() {
        let polys = flatten("M8 1.5v1.9M8 12.6v1.9M1.5 8h1.9");
        assert_eq!(polys.len(), 3);
        assert_eq!(polys[0], vec![(8.0, 1.5), (8.0, 3.4)]);
        let polys = flatten("m3.5 3.5 9 9M12.5 3.5l-9 9");
        assert_eq!(polys[0], vec![(3.5, 3.5), (12.5, 12.5)]);
        assert_eq!(polys[1], vec![(12.5, 3.5), (3.5, 12.5)]);
        let polys = flatten("M1.5 4.3c0-.6.5-1.1 1.1-1.1h3.2z");
        let last = *polys[0].last().unwrap();
        assert!((last.0 - 1.5).abs() < 1e-4 && (last.1 - 4.3).abs() < 1e-4);
    }

    #[test]
    fn arcs_end_where_they_should() {
        let polys = flatten("M3 8a5 5 0 1 0 1.5-3.5");
        let end = *polys[0].last().unwrap();
        assert!(
            (end.0 - 4.5).abs() < 1e-3 && (end.1 - 4.5).abs() < 1e-3,
            "{end:?}"
        );
        // 紧挨着写的标志位。
        let polys = flatten("M11.7 3.2a2.6 2.6 0 0 1 3.7 0");
        let end = *polys[0].last().unwrap();
        assert!((end.0 - 15.4).abs() < 1e-3 && (end.1 - 3.2).abs() < 1e-3);
    }
}
