//! Contracorriente. All design decisions are made in the parameter chart.
//! There are no knots, bitmap masks or traced curves in sheet coordinates.
#[path = "contracorriente/families.rs"]
mod families;
use super::{Mark, Vec2, W};
pub(in crate::gpu) use families::Family;
use std::f32::consts::TAU;

const MERIDIANS: f32 = 24.;
const RINGS: f32 = 14.;
/// Coordinates and angles belong to the mathematical drawing. Pan and zoom
/// are inspection tools and never affect a saved sheet.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::gpu) struct Mapping {
    pub family: Family,
    pub layers: u8,
    pub underlay: Option<Family>,
    pub real: f32,
    pub imaginary: f32,
    pub twist: f32,
    pub inner: f32,
    pub outer: f32,
    pub phase: f32,
    pub rotation: f32,
    pub scale: f32,
}

impl Mapping {
    pub const ORIGINAL: Self = Self {
        family: Family::Reciprocal,
        layers: 15,
        underlay: None,
        real: 0.01,
        imaginary: 0.01,
        twist: -0.82,
        inner: 0.443,
        outer: 0.0171,
        phase: 1.94,
        rotation: 1.67,
        scale: 1.57,
    };
}

// Complex arithmetic in (real, imaginary) coordinates.
fn reciprocal(z: Vec2) -> Vec2 {
    Vec2::new(z.x, -z.y) / z.length_squared()
}

// Conformal Twist Mapping (2), evaluated in the projected surface chart.
impl Mapping {
    fn pole(self, z: Vec2) -> Option<Vec2> {
        let denominator = z + Vec2::new(self.real, self.imaginary);
        (denominator.length_squared() >= 1e-6).then(|| reciprocal(denominator))
    }

    fn project(self, a: f32, b: f32) -> Option<Vec2> {
        let u = TAU * a / MERIDIANS;
        let v = 0.24 + 2.33 * b / RINGS;
        let [x, _, z] = pinsky_vertical::associate(u, v, self.twist);
        let w = Vec2::new(z, x);
        // Two Joukowski terms open the opposing ends of the annulus.
        let shift = Vec2::from_angle(1.25) * 1.58;
        let input = w + self.inner * reciprocal(w) + shift;
        let q = self.pole(input)?;
        let sheet = q + Vec2::from_angle(self.phase).rotate(reciprocal(q)) * self.outer
            - 0.5 * reciprocal(shift);
        Some(
            (Vec2::new(1.004, 1.115) + Vec2::from_angle(self.rotation).rotate(sheet) * self.scale)
                * (0.5 * W),
        )
    }
}

// Intervals in meridian / ring indices. Subdivisions of zero leave a
// window open. Each bit in the mask picks out one reinforced side.
struct Panel {
    a: [f32; 2],
    b: [f32; 2],
    net: [usize; 2],
    rim: u8,
}
const fn panel(a: [f32; 2], b: [f32; 2], net: [usize; 2], rim: u8) -> Panel {
    Panel { a, b, net, rim }
}
const PANELS: &[Panel] = &[
    panel([10.85, 12.37], [10.25, 12.58], [10, 8], 0b1011),
    panel([8.74, 10.93], [5.3, 6.15], [0, 0], 0b1111),
    panel([5.62, 7.89], [0.72, 3.27], [8, 6], 0b1111),
    panel([0.55, 4.76], [4.28, 7.99], [9, 7], 0b1111),
    panel([5.52, 7.39], [9.51, 13.19], [0, 0], 0b0101),
    panel([18.1, 22.86], [10.42, 13.22], [8, 6], 0b1010),
    panel([18.5, 20.72], [5.88, 7.38], [0, 0], 0b1111),
    panel([16.68, 17.73], [1.18, 3.53], [6, 10], 0b0111),
    panel([14.03, 15.6], [0.95, 1.82], [0, 0], 0b1111),
    panel([19., 20.9], [8.68, 9.24], [0, 0], 0b1001),
    panel([9.45, 10.66], [7.41, 9.81], [5, 9], 0b1110),
    panel([15.38, 16.24], [11.5, 12.82], [0, 0], 0b1111),
    panel([20.76, 22.40], [2.06, 4.69], [0, 0], 0b1111),
    panel([7.75, 8.99], [8.13, 11.8], [0, 0], 0b1101),
    panel([16.04, 17.42], [8.31, 9.26], [5, 3], 0b1111),
];

struct Drawing {
    marks: Vec<Mark>,
    layer: u8,
    starts: Vec<usize>,
    original: Option<&'static [usize]>,
    phase_index: usize,
    mapping: Mapping,
}

impl Drawing {
    // Resample the visible part of each pen motion in paper units. This
    // keeps the frequency of wrist drift independent of local magnification.
    fn pen(&mut self, path: &mut Vec<Vec2>, width: f32, ink: u32) {
        if path.len() < 2 {
            path.clear();
            return;
        }
        let phase = (self.phase_index as f32 + 1.) * 2.399963;
        let mut points = vec![];
        let mut distance = 0.;
        let mut next = 0.;
        for pair in path.windows(2) {
            let d = pair[1] - pair[0];
            let len = d.length();
            if len < 0.0001 {
                continue;
            }
            let normal = d.perp() / len;
            while next <= distance + len {
                let t = (next - distance) / len;
                let drift = 1.82 * (next * 0.013 + phase).sin()
                    + 0.92 * (next * 0.031 - phase * 1.64).sin()
                    + 0.51 * (next * 0.092 + phase * 2.1).sin()
                    + 0.33 * (next * 0.177 - phase).sin();
                points.push(pair[0] + t * d + normal * drift);
                next += 4.;
            }
            distance += len;
        }
        if distance > 5. {
            if points.last().unwrap().distance(*path.last().unwrap()) > 1. {
                points.push(*path.last().unwrap());
            }
            let width = width * (1. + 0.083 * (phase * 3.3).sin());
            self.phase_index += 1;
            self.marks.push(Mark {
                layer: self.layer,
                ink,
                width,
                points,
            });
        }
        path.clear();
    }

    fn line(&mut self, a: [f32; 2], b: [f32; 2], width: f32, ink: u32, background: bool) {
        // Keep a line's pen phase when earlier strokes leave the paper.
        self.phase_index = self
            .original
            .map_or(self.marks.len(), |starts| starts[self.starts.len()]);
        self.starts.push(self.phase_index);
        let steps = (((a[1] - a[0]).abs() + (b[1] - b[0]).abs()) * 56.).ceil() as usize;
        let mut path = vec![];
        for i in 0..=steps {
            let t = i as f32 / steps as f32;
            let u = a[0] + t * (a[1] - a[0]);
            let v = b[0] + t * (b[1] - b[0]);
            let reserved = background
                && PANELS
                    .iter()
                    .any(|p| u > p.a[0] && u < p.a[1] && v > p.b[0] && v < p.b[1]);
            // A pole can split one grid line into two independent pen moves.
            if !reserved
                && let Some(p) = self.mapping.project(u, v)
                && p.min_element() > -48.
                && p.max_element() < W + 48.
            {
                path.push(p);
            } else {
                self.pen(&mut path, width, ink);
            }
        }
        self.pen(&mut path, width, ink);
    }
}

pub(super) fn generate(mapping: Mapping) -> Vec<Mark> {
    let mut strokes = vec![];
    if let Some(family) = mapping.underlay {
        let mut back = family.preset();
        back.layers = 1;
        back.underlay = None;
        back.rotation += 0.29 + mapping.phase * 0.12;
        strokes = primary(back);
        for m in &mut strokes {
            m.layer = 4;
            m.width = (m.width * 0.74).min(2.1);
            m.ink = 0x9d9b9f;
        }
    }
    strokes.extend(primary(mapping));
    strokes
}

fn primary(mapping: Mapping) -> Vec<Mark> {
    // Record original stroke numbering once so Reset remains pixel-identical.
    static STARTS: std::sync::LazyLock<Vec<usize>> =
        std::sync::LazyLock::new(|| draw(Mapping::ORIGINAL, None).starts);
    let original = (mapping.family == Family::Reciprocal && mapping != Mapping::ORIGINAL)
        .then(|| STARTS.as_slice());
    let mut result = draw(mapping, original).marks;
    result.retain(|m| mapping.layers & (1 << m.layer) != 0);
    result
}

fn draw(mapping: Mapping, original: Option<&'static [usize]>) -> Drawing {
    let mut drawing = Drawing {
        original,
        marks: vec![],
        layer: 0,
        starts: vec![],
        phase_index: 0,
        mapping,
    };
    if mapping.family != Family::Reciprocal {
        families::compose(&mut drawing);
        return drawing;
    }
    for i in 0..MERIDIANS as usize {
        let u = i as f32;
        let w = match i % 7 {
            1 => 3.9,
            5 => 1.3,
            _ => 2.65,
        };
        drawing.line([u; 2], [0., RINGS], w, 0x595452, true);
    }
    for j in 1..RINGS as usize {
        let v = j as f32;
        drawing.line(
            [0., MERIDIANS],
            [v; 2],
            if j % 4 == 0 { 3.65 } else { 2.4 },
            0x554f54,
            true,
        );
    }
    drawing.layer = 1;
    for p in PANELS {
        for i in 1..p.net[0] {
            let u = p.a[0] + (p.a[1] - p.a[0]) * i as f32 / p.net[0] as f32;
            drawing.line([u; 2], p.b, 3.8, 0x302829, false);
        }
        for j in 1..p.net[1] {
            let v = p.b[0] + (p.b[1] - p.b[0]) * j as f32 / p.net[1] as f32;
            drawing.line(p.a, [v; 2], 2.5, 0x383134, false);
        }
    }
    drawing.layer = 2;
    for p in PANELS {
        for i in 0..2 {
            let weight = |bit| if p.rim & (1u8 << bit) != 0 { 11.5 } else { 2.6 };
            drawing.line([p.a[i]; 2], p.b, weight(i), 0x282328, false);
            drawing.line(p.a, [p.b[i]; 2], weight(i + 2), 0x282328, false);
        }
    }
    drawing.layer = 3;
    for v in [0., RINGS] {
        drawing.line([0., MERIDIANS], [v; 2], 3.4, 0x383237, false);
    }
    for (arc, v, w) in [
        ([-0.86, 7.3], 0., 12.6),
        ([9.5, 17.45], 0., 14.8),
        ([17.9, 20.8], 0., 7.1),
        ([4.8, 10.5], RINGS, 6.2),
        ([11.1, 18.6], RINGS, 13.9),
        ([20.35, 26.38], RINGS, 8.6),
    ] {
        drawing.line(arc, [v; 2], w, 0x211E23, false);
    }
    for (arc, v, w) in [
        ([3., 10.8], 3., 6.1),
        ([15., 22.], 1., 5.2),
        ([18.23, 23.], 8., 7.3),
        ([0., 8.5], 8., 7.3),
        ([10.2, 15.], 13., 6.2),
        ([14.5, 19.3], 12., 3.8),
        ([5., 12.6], 11., 4.2),
    ] {
        drawing.line(arc, [v; 2], w, 0x221E20, true);
    }
    for (u, b, w) in [
        (5., [1., 10.3], 6.4),
        (19., [1., 8.], 8.8),
        (9., [3., 14.], 4.),
        (12., [0., 9.], 6.),
        (21., [3., 9.], 4.),
    ] {
        drawing.line([u; 2], b, w, 0x211E23, true);
    }
    for (arc, v, w) in [
        ([1., 6.8], 0.08, 2.7),
        ([14.2, 17.45], 0.064, 2.2),
        ([5.71, 14.45], 13.91, 2.7),
        ([21.25, 23.8], 12., 6.1),
        ([0., 4.8], 12., 6.1),
        ([8.25, 15.34], 2., 8.1),
        ([9.53, 16.8], 5., 6.4),
        ([6., 9.37], 6., 3.3),
        ([11.45, 16.82], 10., 6.4),
        ([18.13, 22.35], 4., 5.2),
    ] {
        drawing.line(arc, [v; 2], w, 0x211E23, true);
    }
    drawing
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layer_selection_preserves_the_other_strokes() {
        for f in Family::ALL {
            let mut map = f.preset();
            map.underlay = Some(Family::Exponential);
            let all = generate(map);
            assert_eq!(all[0].layer, 4);
            for layer in 0..4 {
                let isolated = generate(Mapping {
                    layers: 1 << layer,
                    underlay: None,
                    ..map
                });
                assert!(!isolated.is_empty(), "Empty {f:?} layer {layer}");
                let expected: Vec<_> = all.iter().filter(|m| m.layer == layer).collect();
                assert_eq!(isolated.len(), expected.len());
                for (m, n) in isolated.iter().zip(expected) {
                    assert_eq!((m.layer, m.ink, m.width), (n.layer, n.ink, n.width));
                    assert_eq!(m.points, n.points);
                }
            }
        }
    }

    #[test]
    fn chart_limits_and_branch_cuts_lift_the_pen() {
        for f in Family::ALL {
            for t in [-1., 0., 1.] {
                for scale in [0.65, 2.8] {
                    let marks = generate(Mapping {
                        real: t,
                        imaginary: -t,
                        scale,
                        twist: t * std::f32::consts::FRAC_PI_2,
                        ..f.preset()
                    });
                    assert!(!marks.is_empty());
                    for m in marks {
                        assert!(m.points.iter().all(|p| p.is_finite()));
                        for edge in m.points.windows(2) {
                            let len = edge[0].distance(edge[1]);
                            assert!(len > 0. && len < 12., "{f:?} invalid pen step {len}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn inverse_and_chart_closure() {
        for z in [Vec2::new(0.5, 0.3), -Vec2::X, Vec2::ZERO] {
            let product = Mapping::ORIGINAL
                .pole(z)
                .unwrap()
                .rotate(z + Vec2::splat(0.01));
            assert!(product.distance(Vec2::X) < 1e-5);
        }
        for j in 0..=RINGS as usize {
            let start = Mapping::ORIGINAL.project(0., j as f32).unwrap();
            let end = Mapping::ORIGINAL.project(MERIDIANS, j as f32).unwrap();
            assert!(start.distance(end) < 0.01);
        }
    }

    #[test]
    fn pen_moves_repeat_and_never_bridge_the_pole() {
        let marks = generate(Mapping::ORIGINAL);
        assert!(marks.len() > 200);
        let replay = generate(Mapping::ORIGINAL);
        assert_eq!(marks.len(), replay.len());
        for (a, b) in marks.iter().zip(replay) {
            assert_eq!(a.points, b.points);
            assert_eq!((a.ink, a.width), (b.ink, b.width));
            assert!(a.width > 0. && a.points.len() >= 2);
            for step in a.points.windows(2) {
                let length = step[0].distance(step[1]);
                assert!(length > 0. && length < 9., "Invalid pen step {length}");
            }
        }
    }
}
