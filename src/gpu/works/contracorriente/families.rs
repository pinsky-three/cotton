//! Planar charts for four maps from Axioms and a fifth-degree polynomial.
//! Motifs are drawn in parameter space so their cross-sections deform with the arcs.
use super::{Drawing, Mapping, Vec2, W, reciprocal};
use glam::vec2;
use std::f32::consts::TAU;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::gpu) enum Family {
    Reciprocal,
    Exponential,
    Sine,
    Mobius,
    Logarithm,
    Polynomial,
}

impl Family {
    pub const ALL: [Self; 6] = [
        Self::Reciprocal,
        Self::Exponential,
        Self::Sine,
        Self::Mobius,
        Self::Logarithm,
        Self::Polynomial,
    ];
    pub fn slug(self) -> &'static str {
        match self {
            Self::Reciprocal => "contracorriente",
            Self::Exponential => "vortice",
            Self::Sine => "marea",
            Self::Mobius => "orbita",
            Self::Logarithm => "falla",
            Self::Polynomial => "roseta",
        }
    }
    pub fn title(self) -> &'static str {
        match self {
            Self::Reciprocal => "Contracorriente",
            Self::Exponential => "Vórtice",
            Self::Sine => "Marea",
            Self::Mobius => "Órbita",
            Self::Logarithm => "Falla",
            Self::Polynomial => "Roseta",
        }
    }
    pub fn layers(self) -> [&'static str; 4] {
        match self {
            Self::Reciprocal => ["Field", "Mesh", "Rims", "Arcs"],
            Self::Exponential => ["Field", "Coil", "Ribs", "Eyes"],
            Self::Sine => ["Field", "Waves", "Ribs", "Loops"],
            Self::Mobius => ["Field", "Discs", "Ticks", "Hubs"],
            Self::Logarithm => ["Field", "Banks", "Ribs", "Isles"],
            Self::Polynomial => ["Field", "Petals", "Veins", "Seeds"],
        }
    }
    pub fn preset(self) -> Mapping {
        let (real, imaginary, twist, inner, outer, phase, rotation, scale) = match self {
            Self::Reciprocal => return Mapping::ORIGINAL,
            Self::Exponential => (0.43, -0.26, 0.36, 0.46, 0.029, 1.92, 5.81, 1.52),
            Self::Sine => (0.12, -0.24, 0.12, 0.23, 0.036, 3.17, 0.76, 1.66),
            Self::Mobius => (0.57, 0.42, 1.27, 0.35, 0.038, 0.43, 0.45, 1.47),
            Self::Logarithm => (0.26, -0.24, 0.64, 0.43, 0.035, 2.61, 0.36, 1.41),
            Self::Polynomial => (0.45, -0.21, 0.32, 0.56, 0.026, 0.31, 0.49, 1.55),
        };
        Mapping {
            family: self,
            underlay: (self == Self::Sine).then_some(Self::Mobius),
            real,
            imaginary,
            twist,
            inner,
            outer,
            phase,
            rotation,
            scale,
            ..Mapping::ORIGINAL
        }
    }
}

const FAINT: u32 = 0x706b6d;
const MID: u32 = 0x443d40;
const DARK: u32 = 0x221e23;

fn polar(t: f32) -> Vec2 {
    Vec2::from_angle(t)
}
fn exp(z: Vec2) -> Vec2 {
    polar(z.y) * z.x.exp()
}
fn sin(z: Vec2) -> Vec2 {
    vec2(z.x.sin() * z.y.cosh(), z.x.cos() * z.y.sinh())
}
fn log(z: Vec2) -> Vec2 {
    vec2(z.length().ln(), z.y.atan2(z.x))
}

impl Drawing {
    // Split at poles, log branch cuts and off-page excursions. Sample each
    // visible piece again in pen() so nib motion has a constant paper pitch.
    fn curve(&mut self, samples: usize, width: f32, ink: u32, point: impl Fn(f32) -> Vec2) {
        let map = self.mapping;
        self.phase_index = 307 * self.layer as usize + self.starts.len() * 5;
        self.starts.push(self.phase_index);
        if map.layers & (1 << self.layer) == 0 {
            return;
        }
        let rot = polar(map.rotation) * (map.scale / 1.57);
        let mut path: Vec<Vec2> = Vec::with_capacity(samples + 1);
        for i in 0..=samples {
            let p = rot.rotate(point(i as f32 / samples as f32));
            let visible = p.is_finite() && p.abs().max_element() < 1.034;
            let q = (p + Vec2::ONE) * (0.5 * W);
            if !visible
                || path
                    .last()
                    .is_some_and(|v| v.distance_squared(q) > 180. * 180.)
            {
                self.pen(&mut path, width, ink);
            }
            if visible {
                path.push(q);
            }
        }
        self.pen(&mut path, width, ink);
    }
}

pub(super) fn compose(d: &mut Drawing) {
    match d.mapping.family {
        Family::Reciprocal => unreachable!(),
        Family::Exponential => vortex(d),
        Family::Sine => tide(d),
        Family::Mobius => orbit(d),
        Family::Logarithm => fault(d),
        Family::Polynomial => rosette(d),
    }
}

// The columns of a rotated strip wind into logarithmic spirals. Perpendicular
// cuts become curved seams. A final fractional linear map bends the whole coil.
fn vortex(d: &mut Drawing) {
    let m = d.mapping;
    let c = vec2(m.real, m.imaginary) * 0.42;
    let pitch = 0.187 + m.twist * 0.044;
    let seam = TAU * pitch;
    let chart = |t: f32, s: f32| {
        let z = exp(vec2(t * pitch + s * seam, t - s * seam * pitch + m.phase));
        z.rotate(reciprocal(Vec2::X + c.rotate(z))) + c * 0.66
    };
    let arc = |d: &mut Drawing, s: f32, a: f32, b: f32, w: f32, ink: u32| {
        d.curve(((b - a).abs() * 86.) as usize + 8, w, ink, |u| {
            chart(a + (b - a) * u, s)
        });
    };
    let rib = |d: &mut Drawing, t: f32, a: f32, b: f32, w: f32, ink: u32| {
        d.curve(36, w, ink, |u| chart(t, a + (b - a) * u));
    };
    let band = 0.22 + 0.36 * m.inner;
    let lip = 0.5 + m.outer * 4.5;
    for i in 0..12 {
        arc(
            d,
            (i as f32 + 0.7) / 12.,
            -13.,
            3.8,
            if i % 5 == 0 { 3.1 } else { 1.9 },
            FAINT,
        );
    }
    for i in 0..65 {
        let t = -13.4 + 0.245 * i as f32;
        rib(d, t, band, 1., 2.1, FAINT);
    }
    d.layer = 1;
    for (s, a, b, w) in [
        (0., -12.1, 4., 12.),
        (0.022, -9.4, 1.4, 3.),
        (band, -11.8, 3., 7.),
        (lip, -12., 0.1, 5.),
        (lip + 0.04, -7.2, 1.5, 3.),
    ] {
        arc(d, s, a, b, w, DARK);
    }
    for (a, b) in [
        (-12., -9.8),
        (-9.42, -7.85),
        (-7.48, -5.8),
        (-5.7, -3.22),
        (-2.8, -1.45),
        (-1.32, 1.8),
    ] {
        arc(d, 0.93 * band, a, b, 5.2, DARK);
        for t in [a, b] {
            rib(d, t, 0., band, 8., DARK);
        }
    }
    d.layer = 2;
    for i in 0..120 {
        let t = -12. + i as f32 * 0.123;
        if (i / 7) % 4 != 2 {
            rib(
                d,
                t,
                0.,
                band * 0.93,
                if i % 7 == 0 { 6.8 } else { 2.75 },
                MID,
            );
        }
    }
    for i in 0..9 {
        let s = 0.10 + 0.76 * (i as f32 / 9.);
        arc(d, band * s, -5.32, -3.66, 2.6, MID);
        arc(d, band * s, -1.71, -0.24, 2.6, MID);
    }
    d.layer = 3;
    for (i, t) in [
        -10.4, -7.9, -6.1, -5.25, -4.2, -3.08, -2.36, -1.4, -0.45, 0.3,
    ]
    .into_iter()
    .enumerate()
    {
        let r = 0.055 + m.outer * 1.65;
        let centre = 0.81 * lip + 0.27;
        for j in 0..=i % 3 {
            let radius = r / (1. + j as f32 * 0.8);
            d.curve(72, if j == 0 { 8.1 } else { 3.4 }, DARK, |u| {
                let p = polar(TAU * u) * radius;
                chart(t + p.x, centre + p.y / seam)
            });
        }
        for j in 0..6 {
            rib(d, t + 0.17 + 0.031 * j as f32, lip, lip + 0.11, 3.3, MID);
        }
    }
}

// Analytic sine displacement. Offset lanes accumulate at critical points
// while the repeated transverse sections describe the folds.
fn tide(d: &mut Drawing) {
    let m = d.mapping;
    let c = vec2(m.real * 1.6, m.imaginary * 0.36);
    let k = vec2(2., 0.1);
    let chart = |x: f32, y: f32| {
        let z = vec2(x, y);
        let wave = sin(k.rotate(z) + c);
        let secondary = sin(z * 1.13 + vec2(m.phase, 0.));
        (z + wave * (0.10 + 0.34 * m.inner) + secondary * (m.outer * 5.8)) * 0.51
    };
    let lane = |x: f32, y: f32| y + 0.23 * m.twist * x + 0.11 * (1.47 * x + m.phase + y).sin();
    let along = |d: &mut Drawing, y: f32, a: f32, b: f32, w: f32, ink: u32| {
        d.curve(((b - a).abs() * 106.) as usize + 10, w, ink, |u| {
            let x = a + (b - a) * u;
            chart(x, lane(x, y))
        });
    };
    let across = |d: &mut Drawing, x: f32, y: f32, h: f32, w: f32, ink: u32| {
        d.curve(52, w, ink, |u| chart(x, lane(x, y + h * u)));
    };
    for i in 0..16 {
        let y = -1.14 + 0.152 * i as f32;
        along(d, y, -3.7, 3.7, if i % 4 == 0 { 3.8 } else { 2.1 }, FAINT);
    }
    for i in 0..17 {
        across(d, -2.56 + i as f32 * 0.32, -1.29, 2.58, 1.95, FAINT);
    }
    d.layer = 1;
    for (y, a, b, w) in [
        (-1.04, -3.4, 3.5, 6.),
        (-0.78, -2.8, 2.65, 11.),
        (-0.61, -3.1, 0.65, 4.8),
        (-0.22, -3.2, 2., 12.),
        (0.025, -2.3, 3.4, 5.8),
        (0.48, -3., 3.3, 8.4),
        (0.92, -2.8, 2.8, 10.2),
        (1.1, -2.9, 3.3, 4.6),
    ] {
        along(d, y, a, b, w, DARK);
        along(d, y + 0.035, a, b, 2.65, MID);
    }
    d.layer = 2;
    for (y, h, a, b, n) in [
        (-1.04, 0.26, -2.4, -0.47, 24),
        (-0.78, 0.17, 0.35, 2.4, 30),
        (-0.22, 0.245, -1.5, -0.31, 26),
        (-0.22, 0.245, 0.72, 1.95, 18),
        (0.48, 0.44, -2., -0.4, 26),
        (0.92, 0.18, -0.1, 2.44, 41),
    ] {
        for i in 0..=n {
            across(
                d,
                a + (b - a) * i as f32 / n as f32,
                y,
                h,
                if i % 7 == 0 { 6.8 } else { 2.85 },
                MID,
            );
        }
    }
    d.layer = 3;
    for (x, y, r, h) in [
        (-1.32, -0.42, 0.31, 0.14),
        (-0.58, 0.27, 0.51, 0.105),
        (0.65, 0.26, 0.48, 0.11),
        (1.35, -0.48, 0.41, 0.12),
        (0.14, 0.7, 0.28, 0.13),
        (-1.7, 1.23, 0.61, 0.16),
    ] {
        for j in 0..4 {
            let scale = 1. - 0.205 * j as f32;
            d.curve(142, if j == 0 { 8. } else { 3. }, DARK, |u| {
                let v = polar(u * TAU) * scale;
                let a = x + v.x * r;
                chart(a, lane(a, y + v.y * h))
            });
        }
    }
}

// A chain of tangent discs on either bank of a line. The projection
// z/(1+c z) is the normalized Möbius chart used in Superficies.
fn orbit(d: &mut Drawing) {
    let m = d.mapping;
    let c = vec2(m.real, m.imaginary) * 0.74;
    let chart = |z: Vec2| z.rotate(reciprocal(Vec2::X + c.rotate(z))) * 0.9 - vec2(0.08, 0.05);
    let line = |d: &mut Drawing, a: Vec2, b: Vec2, w: f32, ink: u32| {
        d.curve(177, w, ink, |t| chart(a.lerp(b, t)));
    };
    let ring = |d: &mut Drawing, p: Vec2, r: f32, a: f32, b: f32, w: f32, ink: u32| {
        d.curve((r * 139. * (b - a).abs()) as usize + 38, w, ink, |t| {
            chart(p + polar(a + t * (b - a)) * r)
        });
    };
    let step = 1. + m.inner * 0.86;
    // Farey neighbours p/q and r/s have separation 1/(qs).
    let mut discs = vec![];
    for side in [1., -1.] {
        for (index, (q, n)) in [(1, 0), (2, 1), (3, 1), (3, 2), (4, 1), (4, 3)]
            .into_iter()
            .enumerate()
        {
            let r = step / (2. * (q * q) as f32);
            for i in -2..=1 {
                let x = (i as f32
                    + n as f32 / q as f32
                    + 0.15
                    + 0.11 * m.twist
                    + if side < 0. { 0.46 } else { 0. })
                    * step;
                let p = vec2(x, side * r);
                discs.push((p, r, index, i));
            }
        }
    }
    for i in 0..21 {
        let y = (i as f32 - 10.) * 0.194;
        line(
            d,
            vec2(-3.7, y),
            vec2(3.7, y),
            if i == 10 { 8.8 } else { 1.65 },
            FAINT,
        );
    }
    for i in 0..17 {
        let x = (i as f32 - 8.) * 0.26;
        line(d, vec2(x, -2.), vec2(x, 2.), 1.6, FAINT);
    }
    d.layer = 1;
    for &(p, r, index, i) in &discs {
        ring(d, p, r, 0., TAU, if index == 0 { 12. } else { 6.8 }, DARK);
        let turn = m.phase + 3.227 * i as f32 + 0.62 * index as f32 + p.y;
        for j in 0..if index == 0 { 11 } else { 2 } {
            let s = 0.95 - j as f32 * 0.066;
            let gap = if j % 4 == 1 {
                0.08
            } else {
                0.6 + 0.44 * (s * 4.).cos()
            };
            ring(
                d,
                p,
                r * s,
                turn + gap,
                turn + TAU - gap,
                if j % 4 == 1 { 5.4 } else { 2.45 },
                MID,
            );
        }
    }
    d.layer = 2;
    for &(p, r, index, i) in &discs {
        if index > 1 {
            continue;
        }
        let turn = m.phase + 3.227 * i as f32 + 0.62 * index as f32 + p.y;
        let count = if index == 0 { 72 } else { 20 };
        for j in 0..count {
            let t = turn + TAU * j as f32 / count as f32;
            let end = polar(t) * r;
            let inner = if j % 16 < 8 { 0.748 } else { 0.884 };
            d.curve(12, if j % 8 == 0 { 6.1 } else { 2.8 }, MID, |u| {
                chart(p + end * (inner + (1. - inner) * u))
            });
        }
    }
    d.layer = 3;
    for &(p, r, index, i) in &discs {
        if index > 1 {
            continue;
        }
        let turn = m.phase + 3.227 * i as f32 + 0.62 * index as f32 + p.y;
        let hub = p + polar(turn) * r * 0.19;
        let hr = r * (0.095 + 2.6 * m.outer);
        for j in 0..4 {
            ring(
                d,
                hub,
                hr * (1. - 0.2 * j as f32),
                0.,
                TAU,
                if j == 0 { 10. } else { 2.9 },
                DARK,
            );
        }
        for j in 0..6 {
            let t = turn + (j as f32 - 2.5) * 0.10;
            d.curve(40, if j % 5 == 0 { 7.4 } else { 2.4 }, MID, |u| {
                chart((hub + hr * polar(t)).lerp(p + r * polar(t), u))
            });
        }
    }
}

// Open log strips. The argument jump on the negative real axis creates
// two sharp banks. The input loop contours bend into long terraces.
fn fault(d: &mut Drawing) {
    let m = d.mapping;
    let c = vec2(m.real, m.imaginary) * 0.56;
    let chart = |t: f32, s: f32| {
        let r = 0.35 + s;
        let v = vec2(t.cos() * r, (1.1 + m.twist * 0.27) * t.sin() * r);
        let z = v + vec2(0.67, 0.) + c;
        let h = log(z) + z * (m.inner - 0.45) * 0.6;
        vec2(h.y, -h.x) * 0.59 + vec2(0., 0.14)
    };
    let ledge = |d: &mut Drawing, s: f32, a: f32, b: f32, w: f32, ink: u32| {
        d.curve(((b - a).abs() * 160.) as usize + 30, w, ink, |u| {
            chart(a + (b - a) * u, s)
        });
    };
    for j in 0..32 {
        let s = -0.29 + 0.079 * j as f32;
        ledge(d, s, 0., TAU, if j % 4 == 0 { 3.8 } else { 2.2 }, FAINT);
    }
    for i in 0..25 {
        let t = TAU * (i as f32 + 0.25) / 25.;
        d.curve(189, 1.9, FAINT, |u| chart(t, -0.27 + 2.46 * u));
    }
    d.layer = 1;
    for (i, s) in [-0.15, 0.01, 0.19, 0.34, 0.49, 0.70, 1.07, 1.51, 2.01]
        .into_iter()
        .enumerate()
    {
        let t = m.phase + 0.53 * (i as f32).sin();
        ledge(d, s, t, t + TAU, if i % 2 == 0 { 11.8 } else { 5.3 }, DARK);
        ledge(d, s + 0.027, t + 0.1, t + 4.6, 2.85, MID);
    }
    d.layer = 2;
    for (i, (s, h)) in [(0.01, 0.18), (0.34, 0.15), (0.70, 0.37), (1.51, 0.5)]
        .into_iter()
        .enumerate()
    {
        let a = m.phase + 0.83 * i as f32;
        for j in 0..76 {
            let t = a + j as f32 * 0.05;
            if (j + 4 * i) % 19 >= 15 {
                continue;
            }
            d.curve(50, if j % 10 == 0 { 6.3 } else { 2.8 }, MID, |u| {
                chart(t, s + u * h)
            });
        }
    }
    d.layer = 3;
    for (a, s) in [
        (0.9, 0.24),
        (3.18, 0.24),
        (4.36, 0.54),
        (2.12, 0.55),
        (1.25, 1.18),
        (3.72, 1.15),
    ] {
        for i in 0..5 {
            let r = 1. - i as f32 * 0.18;
            let h = 0.052 + 0.86 * m.outer;
            d.curve(120, if i == 0 { 8.1 } else { 3.2 }, DARK, |u| {
                let p = polar(u * TAU) * r;
                chart(a + 0.52 * p.x, s + h * (1.2 + p.y))
            });
        }
    }
}

// A fifth harmonic against the first makes four lobes. A quadratic
// coefficient breaks the symmetry without rotating all petals equally.
fn rosette(d: &mut Drawing) {
    let m = d.mapping;
    let c = vec2(m.real, m.imaginary) * 0.28;
    let a = polar(m.phase) * (0.08 + 0.40 * m.inner);
    let chart = |z: Vec2| {
        let z2 = z.rotate(z);
        (z + c.rotate(z2) + a.rotate(z2.rotate(z2).rotate(z))) * 0.82
    };
    for i in 0..22 {
        let r = 0.23 + 0.05 * i as f32;
        d.curve(540, if i % 6 == 1 { 3.7 } else { 2.05 }, FAINT, |t| {
            chart(polar(TAU * t) * r)
        });
    }
    for l in 1..=3 {
        d.layer = l;
        for j in 0..4 {
            let axis = polar((j as f32 * TAU - m.phase) * 0.25);
            let spread = 0.20 + 2.6 * m.outer;
            let leaf = |u: f32, v: f32| {
                let r = 0.16 + 0.92 * u;
                let angle = m.twist * (1. - u) + spread * v * (std::f32::consts::PI * u).sin();
                chart(axis.rotate(polar(angle)) * r)
            };
            match l {
                1 => {
                    for (v, w) in [(-1., 11.4), (-0.88, 3.6), (0., 7.4), (0.84, 2.8), (1., 10.)] {
                        d.curve(149, w, DARK, |t| leaf(t, v));
                    }
                    for i in 0..4 {
                        d.curve(100, 2.7, MID, |t| {
                            leaf(0.14 + 0.75 * t, 0.16 + 0.14 * i as f32)
                        });
                    }
                }
                2 => {
                    for i in 1..31 {
                        let s = i as f32 / 34.;
                        let side = if (i / 6 + j) % 3 == 0 { 1. } else { -1. };
                        d.curve(26, if i % 6 == 1 { 5. } else { 2.95 }, MID, |t| {
                            leaf(s + 0.080 * t, side * t)
                        });
                    }
                }
                _ => {
                    let seed = |v: Vec2| {
                        chart(
                            axis.rotate(polar(0.785 + m.twist * 0.49))
                                .rotate(vec2(0.57, 0.) + v),
                        )
                    };
                    for i in 0..8 {
                        let r = 1. - 0.111 * i as f32;
                        d.curve(92, if i == 0 || i == 5 { 7.8 } else { 3.2 }, DARK, |t| {
                            seed(polar(TAU * t) * vec2(0.249, 0.116) * r)
                        });
                    }
                }
            }
        }
    }
}
