const PASS_ROWS: usize = 3;
pub(super) const PITCH: f32 = (PASS_ROWS * TILE) as f32;

pub(super) struct Motion {
    pub intervals: Vec<[f32; 4]>,
    weight: f32,
}

impl Motion {
    fn line(m: &Mark) -> Self {
        let mut length = 0.;
        let mut intervals: Vec<_> = m
            .points
            .windows(2)
            .map(|e| {
                let from = length;
                length += e[0].distance(e[1]);
                [from, length, 0., 0.]
            })
            .collect();
        for s in &mut intervals {
            s[0] /= length;
            s[1] /= length;
        }
        // More screen time for structural outlines than for light construction lines.
        let mut weight = 0.33 + (length / 450.).sqrt() * (0.48 + m.width.min(14.) * 0.105);
        if m.width < 2.5 && (m.ink >> 16) > 90 {
            weight *= 0.42;
        }
        Self { intervals, weight }
    }

    fn wash(m: &Mark) -> Self {
        // Clip the polygon edges to each broad swath, then traverse its
        // horizontal extent. Reverse direction on successive passes.
        let mut distance = 0.;
        let mut intervals = Vec::new();
        for i in 0..super::NY.div_ceil(PASS_ROWS) {
            let y = i as f32 * PITCH;
            let mut lo = W;
            let mut hi = 0f32;
            for e in m.points.windows(2) {
                let (a, b) = (e[0], e[1]);
                if a.y.max(b.y) < y - 10. || a.y.min(b.y) > y + PITCH + 10. {
                    continue;
                }
                for bound in [y - 10., y + PITCH + 10.] {
                    let t = if a.y == b.y {
                        f32::from(bound > a.y)
                    } else {
                        ((bound - a.y) / (b.y - a.y)).clamp(0., 1.)
                    };
                    let x = a.lerp(b, t).x;
                    lo = lo.min(x);
                    hi = hi.max(x);
                }
            }
            let from = distance;
            distance += (hi - lo).max(0.);
            if i % 2 != 0 {
                std::mem::swap(&mut lo, &mut hi);
            }
            intervals.push([from, distance, lo, hi]);
        }
        for s in &mut intervals {
            s[0] /= distance;
            s[1] /= distance;
        }
        let weight = 1.3 + 3.7 * (distance / 1000.).sqrt();
        Self { intervals, weight }
    }
}

pub(super) fn schedule(marks: &[Mark]) -> Vec<Motion> {
    let mut motion: Vec<_> = marks
        .iter()
        .map(|m| {
            if m.width == 0. {
                Motion::wash(m)
            } else {
                Motion::line(m)
            }
        })
        .collect();
    let total = motion.iter().map(|m| m.weight).sum::<f32>();
    let mut cursor = 0.;
    for m in &mut motion {
        let start = cursor / total;
        cursor += m.weight;
        let end = cursor / total;
        for s in &mut m.intervals {
            s[0] = start + s[0] * (end - start);
            s[1] = start + s[1] * (end - start);
        }
    }
    motion
}
