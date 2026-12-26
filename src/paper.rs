//! A reproducible, non-tiling sheet. One height field supplies both the
//! lighting gradients and the contact/permeability variations.
use crate::model::{H, Point, W};

pub const SCALE: usize = 2;
pub const WIDTH: usize = W * SCALE;
pub const HEIGHT: usize = H * SCALE;

pub struct Paper {
    pub cells: Vec<Site>,
    pub relief: Vec<f32>,
    pub strands: Vec<Strand>,
}
// Visible centreline samples in millimetres, at 15 µm arc intervals.
pub struct Strand {
    pub points: Vec<Point>,
    pub elevation: f32,
}

#[derive(Clone, Copy, Default)]
pub struct Site {
    pub height: f32,
    pub openness: f32,
    // Local fibre alignment in double angle coordinates.
    pub axis: [f32; 2],
}

struct Random(u32);
impl Random {
    fn unit(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(1664525).wrapping_add(1013904223);
        (self.0 >> 8) as f32 / 16777216.
    }
}

impl Paper {
    pub fn new(seed: u32) -> Self {
        let mut rng = Random(seed);
        let mut relief = vec![0.; WIDTH * HEIGHT];
        let mut strands = Vec::new();
        let mut cells = vec![Site::default(); W * H];
        // Random formation at the scale of the felt and fibre bundles.
        for (pitch, gain) in [(53, 0.58), (19, 0.38), (7, 0.19), (3, 0.10)] {
            let stride = WIDTH / pitch + 2;
            let lattice: Vec<_> = (0..stride * (HEIGHT / pitch + 2))
                .map(|_| (rng.unit() + rng.unit() - 1.) * gain)
                .collect();
            let smooth = |i: usize| {
                let t = (i % pitch) as f32 / pitch as f32;
                t * t * (3. - 2. * t)
            };
            for (y, row) in relief.as_chunks_mut::<WIDTH>().0.iter_mut().enumerate() {
                let v = smooth(y);
                for (x, z) in row.iter_mut().enumerate() {
                    let i = y / pitch * stride + x / pitch;
                    let u = smooth(x);
                    let blend = |i: usize| lattice[i] * (1. - u) + lattice[i + 1] * u;
                    *z += blend(i) * (1. - v) + blend(i + stride) * v;
                }
            }
        }
        // Adapt the studio print viewer's bilinear thread splats. A visible
        // segment represents an exposed part of a much longer cotton fibre.
        for _ in 0..WIDTH * HEIGHT / 15 {
            let mut x = rng.unit() * (WIDTH as f32 + 80.) - 40.;
            let mut y = rng.unit() * (HEIGHT as f32 + 80.) - 40.;
            let mut angle = rng.unit() * std::f32::consts::TAU;
            let bend = (rng.unit() - 0.5) * 0.06;
            let length = 10 + (rng.unit() * 75.) as usize;
            let amplitude = (rng.unit() - 0.38) * 0.44;
            // The upper portion of the relief distribution is exposed.
            let mut points = Vec::new();
            for t in 0..length {
                let (dy, dx) = angle.sin_cos();
                x += dx;
                y += dy;
                angle += bend + 0.12 * (rng.unit() - 0.5);
                if x < 0. || y < 0. || x >= (WIDTH - 1) as f32 || y >= (HEIGHT - 1) as f32 {
                    if !points.is_empty() {
                        strands.push(Strand {
                            points: std::mem::take(&mut points),
                            elevation: amplitude,
                        });
                    }
                    continue;
                }
                if amplitude > 0.015 {
                    points.push([(x + 0.5) * 0.015, (y + 0.5) * 0.015]);
                }
                let k = x as usize + y as usize * WIDTH;
                let z = amplitude * (std::f32::consts::PI * t as f32 / length as f32).sin();
                let (u, v) = (x.fract(), y.fract());
                relief[k] += z * (1. - u) * (1. - v);
                relief[k + 1] += z * u * (1. - v);
                relief[k + WIDTH] += z * (1. - u) * v;
                relief[k + WIDTH + 1] += z * u * v;
                let a = &mut cells[x as usize / SCALE + y as usize / SCALE * W].axis;
                a[0] += dx * dx - dy * dy;
                a[1] += 2. * dx * dy;
            }
            if points.len() > 1 {
                strands.push(Strand {
                    points,
                    elevation: amplitude,
                });
            }
        }
        for (i, z) in relief.iter_mut().enumerate() {
            *z += (rng.unit() + rng.unit() - 1.) * 0.09;
            cells[i % WIDTH / SCALE + i / WIDTH / SCALE * W].height += *z / (SCALE * SCALE) as f32;
        }
        for s in &mut cells {
            let norm = (s.axis[0] * s.axis[0] + s.axis[1] * s.axis[1] + 10.).sqrt();
            s.axis = s.axis.map(|a| a / norm);
            s.openness = (1. - 0.48 * s.height + 0.52 * (rng.unit() - 0.5)).clamp(0.55, 1.5);
        }
        // Keep cells touched by a short stroke near each other in memory.
        strands.retain(|s| s.points.len() > 1);
        strands.sort_by_key(|s| {
            let [x, y] = s.points[s.points.len() / 2];
            (y as usize, x as usize)
        });
        Self {
            cells,
            relief,
            strands,
        }
    }
}
