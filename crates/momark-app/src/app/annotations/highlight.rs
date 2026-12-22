//! 正文标注的短时状态。每帧只采样时钟，不重建锚点或装饰集合。
use std::ops::Range;
use std::time::{Duration, Instant};

use super::{
    AnnotationsHost,
    card::{RELAY, RELAY_DELAY},
};
use crate::theme::CubicBezier;

const ACTIVE: Duration = Duration::from_millis(2200);
const FLASH: Duration = Duration::from_millis(3600);
const EASE: CubicBezier = CubicBezier::new(0.42, 0.0, 0.58, 1.0);

pub(crate) struct Locate {
    started: Instant,
    animate: bool,
    target: Target,
}

enum Target {
    Current(String),
    History {
        ranges: Vec<Range<usize>>,
        block: bool,
    },
}

impl Locate {
    pub(super) fn current(id: &str, animate: bool) -> Self {
        Self {
            started: Instant::now(),
            animate,
            target: Target::Current(id.to_owned()),
        }
    }

    pub(super) fn history(ranges: Vec<Range<usize>>, block: bool, animate: bool) -> Self {
        Self {
            started: Instant::now(),
            animate,
            target: Target::History { ranges, block },
        }
    }

    pub(super) fn expired(&self, now: Instant) -> bool {
        now.duration_since(self.started)
            >= match self.target {
                Target::Current(_) => ACTIVE,
                Target::History { .. } => FLASH,
            }
    }
}

#[derive(Default)]
pub(crate) struct AnnotationPaint<'a> {
    pub(crate) active: Option<usize>,
    pub(crate) pulse: Option<f32>,
    pub(crate) relay: Option<(usize, f32)>,
    pub(crate) flash: &'a [Range<usize>],
    pub(crate) flash_alpha: f32,
    pub(crate) block_outline: Option<f32>,
}

fn sample(t: f32, keys: &[(f32, f32)], ease: CubicBezier) -> f32 {
    for pair in keys.windows(2) {
        let (start, a) = pair[0];
        let (end, b) = pair[1];
        if t <= end {
            return a + (b - a) * ease.sample((t - start) / (end - start));
        }
    }
    keys.last().unwrap().1
}

impl AnnotationsHost {
    pub(crate) fn annotation_paint(&self, now: Instant) -> AnnotationPaint<'_> {
        let editing = self
            .composer
            .as_ref()
            .and_then(|c| c.fx.editing.as_ref())
            .or_else(|| self.ui.editing.as_ref().map(|(id, _)| id));
        let mut paint = AnnotationPaint {
            active: editing.and_then(|id| self.order.get(id).copied()),
            ..Default::default()
        };
        if let Some((id, start)) = &self.relay
            && let Some(&index) = self.order.get(id)
        {
            let t = now
                .duration_since(*start)
                .saturating_sub(RELAY_DELAY)
                .div_duration_f32(RELAY);
            paint.relay = Some((
                index,
                sample(
                    t,
                    &[(0., 0.), (0.55, 0.22), (1., 0.14)],
                    CubicBezier::STANDARD,
                ),
            ));
        }
        let Some(locate) = self.locate.as_ref().filter(|l| !l.expired(now)) else {
            return paint;
        };
        let elapsed = now.duration_since(locate.started);
        match &locate.target {
            Target::Current(id) if editing.is_none() => {
                paint.active = self.order.get(id).copied();
                let t = elapsed.as_secs_f32() / 1.2;
                if locate.animate && t < 1.0 {
                    paint.pulse = Some(sample(t, &[(0., 0.20), (0.45, 0.44), (1., 0.20)], EASE));
                }
            }
            Target::Current(_) => {}
            Target::History { ranges, block } => {
                paint.flash = ranges;
                let t = if locate.animate {
                    elapsed.div_duration_f32(FLASH)
                } else {
                    0.75
                };
                let flash = |a, b, c, d| {
                    sample(
                        t,
                        &[
                            (0., a),
                            (0.12, b),
                            (0.26, c),
                            (0.40, b),
                            (0.75, d),
                            (1., 0.),
                        ],
                        EASE,
                    )
                };
                if *block {
                    paint.flash_alpha = flash(0., 0.14, 0.06, 0.10);
                    paint.block_outline = Some(flash(0., 0.85, 0.4, 0.7));
                } else {
                    paint.flash_alpha = flash(0.10, 0.55, 0.25, 0.40);
                }
            }
        }
        paint
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pulse_relay_and_history_use_independent_clocks() {
        let mut host = AnnotationsHost::default();
        host.order.insert("a".into(), 2);
        host.locate = Some(Locate::current("a", true));
        let start = host.locate.as_ref().unwrap().started;
        let at = |ms| host.annotation_paint(start + Duration::from_millis(ms));
        assert_eq!(at(0).active, Some(2));
        assert!((at(540).pulse.unwrap() - 0.44).abs() < 0.001);
        assert_eq!(at(1200).pulse, None);
        assert_eq!(at(2199).active, Some(2));
        assert_eq!(at(2200).active, None);
        host.locate = Some(Locate::history(vec![2..9, 16..21], false, true));
        let start = host.locate.as_ref().unwrap().started;
        host.relay = Some(("a".into(), start));
        let at = |ms| host.annotation_paint(start + Duration::from_millis(ms));
        assert_eq!(at(50).relay, Some((2, 0.)));
        assert!((at(346).relay.unwrap().1 - 0.22).abs() < 0.001);
        assert!((at(580).relay.unwrap().1 - 0.14).abs() < 0.001);
        assert!(at(432).flash_alpha > at(936).flash_alpha);
        assert!(at(1440).flash_alpha > at(936).flash_alpha);
        assert!(at(3600).flash.is_empty());
    }
}
