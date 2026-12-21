//! 墨记 1.x 的 CSS `transition`：属性值变化时从当前值按指定时长与缓动过渡到新值。
//!
//! 界面元素每帧按状态算出目标值（如悬停时横线伸长 1.45 倍），交给 [`Tweens::value`] 换成
//! 过渡中的当前值；目标变化时从当前位置重新起步，中途反向也不会跳变，与浏览器的行为一致。

use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};

use web_time::{Duration, Instant};

use crate::theme::CubicBezier;

/// 一个属性的过渡。
#[derive(Debug, Clone, Copy)]
struct Tween {
    from: f32,
    to: f32,
    start: Instant,
    duration: Duration,
    curve: CubicBezier,
    /// 最近一次读取的时刻：久未读取的过渡（元素已不再绘制）被清除。
    used: Instant,
}

impl Tween {
    fn at(&self, now: Instant) -> f32 {
        let total = self.duration.as_secs_f32();
        if total <= 0.0 {
            return self.to;
        }
        let t = (now.saturating_duration_since(self.start).as_secs_f32() / total).min(1.0);
        self.from + (self.to - self.from) * self.curve.sample(t)
    }

    fn done(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.start) >= self.duration
    }
}

/// 按键区分的一组属性过渡。
#[derive(Debug, Default)]
pub(crate) struct Tweens {
    map: RefCell<HashMap<u64, Tween>>,
    /// 动态效果关闭时直接取目标值。
    pub(crate) off: bool,
}

/// 由元素标签 `tag` 与下标 `index` 组成过渡的键。
pub(crate) fn key(tag: &str, index: impl Hash) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    tag.hash(&mut h);
    index.hash(&mut h);
    h.finish()
}

impl Tweens {
    /// 返回键 `key` 的属性在目标为 `target` 时的当前值：第一次出现时直接取目标值；目标变化时
    /// 从当前值起按 `duration`、`curve` 过渡。
    pub(crate) fn value(
        &self,
        key: u64,
        target: f32,
        duration: Duration,
        curve: CubicBezier,
    ) -> f32 {
        let now = Instant::now();
        let mut map = self.map.borrow_mut();
        // 测试中直接取目标值：截图与状态断言不依赖实际时间。
        if self.off || cfg!(test) {
            map.remove(&key);
            return target;
        }
        match map.get_mut(&key) {
            None => {
                map.insert(
                    key,
                    Tween {
                        from: target,
                        to: target,
                        start: now.checked_sub(duration).unwrap_or(now),
                        duration,
                        curve,
                        used: now,
                    },
                );
                target
            }
            Some(tween) => {
                tween.used = now;
                if (tween.to - target).abs() > 1e-4 {
                    let current = tween.at(now);
                    *tween = Tween {
                        from: current,
                        to: target,
                        start: now,
                        duration,
                        curve,
                        used: now,
                    };
                }
                tween.at(now)
            }
        }
    }

    /// 颜色按 RGBA 四个分量分别过渡（同 CSS `background-color` / `color` 的过渡）。
    pub(crate) fn color(
        &self,
        key: u64,
        target: momark_render::Color,
        duration: Duration,
        curve: CubicBezier,
    ) -> momark_render::Color {
        let part = |i: u64, v: f32| self.value(key.wrapping_add(i), v, duration, curve);
        momark_render::Color {
            r: part(1, target.r),
            g: part(2, target.g),
            b: part(3, target.b),
            a: part(4, target.a),
        }
    }

    /// 是否有过渡还没结束（需要继续重绘）。
    pub(crate) fn animating(&self) -> bool {
        let now = Instant::now();
        self.map.borrow().values().any(|t| !t.done(now))
    }

    /// 清除一秒内没有读取过的过渡（对应的元素已不再绘制）。
    pub(crate) fn prune(&mut self) {
        let now = Instant::now();
        self.map
            .get_mut()
            .retain(|_, t| now.saturating_duration_since(t.used) < Duration::from_secs(1));
    }
}
