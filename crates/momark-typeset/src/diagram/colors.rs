//! 图内颜色只作用于本次排版。仅解析配色数据，其他配置由宿主决定。
use super::{Color, Diagram, Look, mermaid, mix, presets};
use mermaid::{Paint, parse_color};
use serde_yaml::Value;

pub(super) fn legible(ink: Color, fill: Color) -> Color {
    if ink == fill {
        return if fill.luminance() > 0.18 {
            Color::hex(0)
        } else {
            Color::hex(0xffffff)
        };
    }
    ink.readable(fill, 4.5)
}

impl Look {
    pub(super) fn palette(&self, i: usize) -> Color {
        Color::hex(self.series[i % self.series_len])
    }

    pub(super) fn node(&self, role: usize, paint: Paint) -> Self {
        let hue = self.palette(role);
        let fill = paint
            .fill
            .or(self.primary.fill)
            .map(Color::hex)
            .unwrap_or_else(|| mix(self.label_bg, hue, if self.dark { 0.21 } else { 0.115 }));
        let border = paint
            .stroke
            .or(self.primary.stroke)
            .map(Color::hex)
            .unwrap_or_else(|| mix(self.label_bg, hue, 0.76));
        let ink = paint
            .color
            .or(self.primary.color)
            .map(Color::hex)
            .unwrap_or(self.text);
        Self {
            text: legible(ink, fill),
            fill,
            border,
            stroke_width: paint.width,
            ..*self
        }
    }

    pub(super) fn configured(mut self, source: &str, diagram: &Diagram) -> Self {
        let config = config(source);
        let name = config["theme"].as_str().unwrap_or("");
        let procedural = matches!(
            diagram,
            Diagram::Flow(_) | Diagram::Sequence(_) | Diagram::Class(_) | Diagram::Er(_)
        );
        let preset = presets::preset(name, self.dark).or_else(|| {
            if procedural {
                presets::preset("studio", self.dark)
            } else {
                None
            }
        });
        if let Some(colors) = preset {
            self.series[..8].copy_from_slice(&colors);
            self.series[8..].copy_from_slice(&colors[..4]);
            self.series_len = 8;
            self.title = legible(self.palette(0), self.label_bg);
        }
        let vars = &config["themeVariables"];
        let color = |k: &str| vars[k].as_str().and_then(parse_color);
        if let Some(map) = vars.as_mapping() {
            for (key, value) in map {
                let Some(key) = key.as_str() else { continue };
                let index = if matches!(diagram, Diagram::Pie(_)) && key.starts_with("pie") {
                    key[3..]
                        .parse::<usize>()
                        .ok()
                        .and_then(|n| n.checked_sub(1))
                } else {
                    key.strip_prefix("cScale")
                        .and_then(|n| n.parse::<usize>().ok())
                };
                if let Some(i) = index.filter(|&i| i < self.series.len())
                    && let Some(rgb) = value.as_str().and_then(parse_color)
                {
                    self.series[i] = rgb;
                    self.series_len = self.series_len.max(i + 1);
                }
            }
        }
        if procedural {
            self.primary = Paint {
                fill: color("primaryColor"),
                stroke: color("primaryBorderColor"),
                color: color("primaryTextColor"),
                width: None,
            };
            if matches!(diagram, Diagram::Sequence(_)) {
                self.primary.fill = color("actorBkg").or(self.primary.fill);
                self.primary.stroke = color("actorBorder").or(self.primary.stroke);
                self.primary.color = color("actorTextColor").or(self.primary.color);
            }
            self.head = mix(
                self.label_bg,
                self.palette(0),
                if self.dark { 0.22 } else { 0.14 },
            );
            self.border = mix(self.label_bg, self.palette(0), 0.52);
            self.group_fill = color("clusterBkg")
                .map(Color::hex)
                .unwrap_or_else(|| mix(self.label_bg, self.palette(0), 0.045));
            self.group_border = color("clusterBorder")
                .map(Color::hex)
                .unwrap_or(self.border);
            self.title = legible(self.title, self.group_fill);
        }
        if let Some(rgb) = color("lineColor") {
            self.line = Color::hex(rgb);
        }
        self
    }
}

// 只读取图头，普通图跳过 YAML 解析；限制配置长度，避免重复解析大段正文。
fn config(source: &str) -> Value {
    const MAX: usize = 16 * 1024;
    let source = source.trim_start();
    if source.lines().next().is_some_and(|l| l.trim() == "---") {
        let mut header = String::new();
        for line in source.lines().skip(1) {
            if line.trim() == "---" {
                let mut doc = serde_yaml::from_str::<Value>(&header).unwrap_or_default();
                return doc
                    .as_mapping_mut()
                    .and_then(|m| m.remove("config"))
                    .unwrap_or_default();
            }
            if header.len() + line.len() > MAX {
                break;
            }
            header.push_str(line);
            header.push('\n');
        }
    } else {
        for line in source
            .lines()
            .map(str::trim)
            .take_while(|l| l.starts_with("%%") || l.is_empty())
        {
            if let Some(init) = line
                .strip_prefix("%%{init:")
                .and_then(|l| l.strip_suffix("}%%"))
                && init.len() <= MAX
            {
                return serde_yaml::from_str(init).unwrap_or_default();
            }
        }
    }
    Value::Null
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_presets_keep_node_labels_readable() {
        for dark in [true, false] {
            let (ink, page) = if dark {
                (0xfafafa, 0x212121)
            } else {
                (0x202020, 0xffffff)
            };
            let base = Look::new(
                Color::hex(ink),
                Color::hex(page),
                Color::hex(0x446699),
                dark,
            );
            for name in [
                "studio",
                "monograph",
                "prism",
                "swiss",
                "tokyo",
                "gruvbox",
                "high-contrast",
                "aurora",
            ] {
                let src = format!("---\nconfig:\n  theme: {name}\n---\nflowchart LR\n A --> B");
                let look = base.configured(&src, &mermaid::parse(&src).unwrap());
                assert_eq!(&look.series[..8], &presets::preset(name, dark).unwrap());
                for role in 0..8 {
                    for fill in [None, Some(ink), Some(0x777777)] {
                        let node = look.node(
                            role,
                            Paint {
                                fill,
                                ..Default::default()
                            },
                        );
                        assert!(node.text.contrast(node.fill) >= 4.5);
                    }
                }
            }
        }
    }
}
