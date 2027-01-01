//! Convert the visible patch to real plot moves. Only the six mobile
//! channels in the transport solver are available in this approximation.
use super::{Mark, Piece, Vec2};
use crate::{
    gpu::scan,
    model::{CENTER, PENS, Pen, SIZE},
    study::Plot,
};

fn clip(a: Vec2, b: Vec2, lo: Vec2, hi: Vec2) -> Option<(Vec2, Vec2)> {
    let d = b - a;
    let (mut start, mut end) = (0f32, 1f32);
    for i in 0..2 {
        if d[i].abs() < 1e-6 {
            if a[i] < lo[i] || a[i] > hi[i] {
                return None;
            }
        } else {
            let u = (lo[i] - a[i]) / d[i];
            let v = (hi[i] - a[i]) / d[i];
            start = start.max(u.min(v));
            end = end.min(u.max(v));
        }
    }
    (end > start).then(|| ((a + d * start).clamp(lo, hi), (a + d * end).clamp(lo, hi)))
}
fn pen(rgb: u32, diameter: f32) -> Pen {
    let [_, r, g, b] = rgb.to_be_bytes();
    let (ink, strength) = if r > 200 {
        if g > 180 {
            (4, 0.72)
        } else {
            (scan::ORANGE, 0.55)
        }
    } else if g > b && g > 100 {
        if r > 100 {
            (scan::OLIVE, 0.56)
        } else {
            (scan::EMERALD, 1.15)
        }
    } else if b > g + 20 {
        if g > 100 {
            (3, 1.55)
        } else if b > 145 {
            (1, 0.96)
        } else {
            (1, 1.6)
        }
    } else {
        (0, (1. - r as f32 / 225.).max(0.14) * 1.4)
    };
    Pen {
        diameter,
        flow: diameter * 420.,
        ink,
        strength,
        ..PENS[0]
    }
}
impl Piece {
    pub(in crate::gpu) fn replay(&self, centre: Vec2) -> Plot {
        let mut plot = Plot::default();
        let mm = self.mm();
        let mut marks = self.marks();
        let local = |v: Vec2| (v - centre) * mm + Vec2::from_array(CENTER);
        for mark in &mut marks {
            for p in &mut mark.points {
                *p = local(*p);
            }
        }
        let size = Vec2::from_array(SIZE);
        let (lo, hi) = if self.dpi == 2400 {
            (
                local(Vec2::new(302., 301.)).max(Vec2::ZERO),
                local(Vec2::new(2334., 3455.)).min(size),
            )
        } else {
            (Vec2::ZERO, size)
        };
        if !lo.cmplt(hi).all() {
            return plot;
        }
        // Sweep the visible wash boundaries in order. Only the topmost
        // colour is hatched, avoiding a flood of buried background passes.
        let washes: Vec<&Mark> = marks.iter().filter(|m| m.width == 0.).collect();
        if !washes.is_empty() {
            let mut active = vec![false; washes.len()];
            let mut events = Vec::new();
            for row in 0..60 {
                let y = (row as f32 + 0.5) * 0.4;
                if y < lo.y || y > hi.y {
                    continue;
                }
                events.clear();
                active.fill(false);
                for (i, m) in washes.iter().enumerate() {
                    for e in m.points.windows(2) {
                        let (a, b) = (e[0], e[1]);
                        if (a.y > y) != (b.y > y) {
                            events.push((a.x + (y - a.y) * (b.x - a.x) / (b.y - a.y), i));
                        }
                    }
                }
                events.sort_by(|a, b| a.0.total_cmp(&b.0));
                let mut left = lo.x;
                for &(x, i) in &events {
                    let right = x.clamp(lo.x, hi.x);
                    if right > left + 0.02
                        && let Some(index) = active.iter().rposition(|&v| v)
                    {
                        let mut nib = pen(washes[index].ink, 0.74);
                        nib.flow = 550.;
                        let inset = (0.25 * (right - left)).min(0.18);
                        plot.line(nib, [left + inset, y], [right - inset, y], 80.);
                    }
                    left = right;
                    active[i] = !active[i];
                }
            }
        }
        for m in marks.iter().filter(|m| m.width > 0.) {
            let nib = pen(m.ink, (m.width * mm).max(0.04));
            for e in m.points.windows(2) {
                if let Some((a, b)) = clip(e[0], e[1], lo, hi) {
                    plot.line(nib, a.to_array(), b.to_array(), 60.);
                }
            }
        }
        plot
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gpu::works::PIECES;
    #[test]
    fn dry_recipes_cover_both_sheets_and_replay_in_bounds() {
        for piece in &PIECES {
            let marks = piece.marks();
            assert!(marks.len() > 100);
            assert!(marks.iter().all(|m| m.width >= 0.
                && m.points.len() > 1
                && m.points.iter().all(|p| p.is_finite())));
            let mut plot = piece.replay(piece.extent() * 0.5);
            let mut coloured = false;
            let mut carbon = false;
            while plot.pending() {
                plot.advance(|pen, a, b, dt| {
                    assert!(dt > 0. && pen.flow > 0.);
                    for [x, y] in [a, b] {
                        assert!((0. ..=SIZE[0]).contains(&x) && (0. ..=SIZE[1]).contains(&y));
                    }
                    coloured |= pen.ink > 0;
                    carbon |= pen.ink == 0;
                });
            }
            assert!(carbon);
            assert_eq!(coloured, !piece.generated());
        }
    }
}
