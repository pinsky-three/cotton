//! Orthographic fibre microscope. Rings are shared at adjacent samples.
//! The camera owns only a visibility cache. Nothing in the graph depends
//! on magnification, orientation, clipping or this raster's resolution.
use crate::{
    microscope::{HEIGHT, View, WIDTH},
    model::*,
    network::*,
};
use glam::{Vec2, Vec3, vec2, vec3};
use rayon::prelude::*;

pub const PLANE: f32 = 0.04;
const SIDES: usize = 12;
const ROWS: usize = 16;

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Orbit {
    pub tilt: f32,
    pub yaw: f32,
}

impl Orbit {
    pub const OBLIQUE: Self = Self {
        tilt: 48.,
        yaw: -22.,
    };
    pub fn axes(self) -> [Vec3; 3] {
        let (sy, cy) = self.yaw.to_radians().sin_cos();
        let (st, ct) = self.tilt.to_radians().sin_cos();
        let x = vec3(cy, sy, 0.);
        let y = vec3(-sy * ct, cy * ct, -st);
        [x, y, x.cross(y)]
    }
    // World positions and projected positions are both measured in mm.
    pub fn project(self, view: View, p: Vec3) -> Point {
        let [x, y, _] = self.axes();
        let c = Vec2::from_array(view.center);
        let q = p - c.extend(PLANE);
        (c + vec2(q.dot(x), q.dot(y))).to_array()
    }
    pub fn unproject(self, view: View, p: Point, z: f32) -> Point {
        let [x, y, _] = self.axes();
        let c = Vec2::from_array(view.center);
        let q = Vec2::from_array(p) - c;
        let ct = y.truncate().length();
        (c + x.truncate() * q.x + x.truncate().perp() * ((q.y - y.z * (z - PLANE)) / ct)).to_array()
    }
}

#[derive(Clone, Copy, Default)]
pub struct Pixel {
    pub sample: u32,
    pub t: f32,
    pub z: f32,
    pub light: f32,
}
#[derive(Clone, Copy, Default)]
struct Vertex {
    pos: Vec2,
    z: f32,
    diffuse: f32,
    side: f32,
}

struct Camera {
    axes: [Vec3; 3],
    center: Vec3,
    scale: f32,
}
impl Camera {
    fn screen(&self, p: Vec3) -> Vec2 {
        let d = p - self.center;
        vec2(WIDTH as f32, HEIGHT as f32) * 0.5
            + self.scale * vec2(d.dot(self.axes[0]), d.dot(self.axes[1]))
    }
    fn ring(&self, net: &Network, i: usize) -> [Vertex; SIDES] {
        let n = &net.nodes[i];
        let end = |id: u32| {
            if id == NONE {
                n.xyz()
            } else {
                net.nodes[id as usize].xyz()
            }
        };
        let tangent = (end(n.links[1]) - end(n.links[0])).normalize();
        let across = Vec3::Z.cross(tangent).normalize();
        let up = tangent.cross(across);
        let phase = (i % 65536) as f32 * 0.245 + (n.strand % 83) as f32;
        let (s, c) = (0.84 * phase.sin()).sin_cos();
        let u = c * across + s * up;
        let v = c * up - s * across;
        let radius = 0.0005
            * n.diameter
            * if n.links[..2].contains(&NONE) {
                0.09
            } else {
                1.
            };
        let aspect = 0.42 + 0.13 * (phase * 1.4).sin();
        let sun = vec3(-0.41, -0.45, 0.79);
        std::array::from_fn(|k| {
            let (b, a) = (k as f32 * std::f32::consts::TAU / SIDES as f32).sin_cos();
            let fold = 1. - 0.31 * (-14. * a * a).exp();
            let p = n.xyz() + radius * (a * u + b * aspect * fold * v);
            let normal = (u * (a * aspect) + v * b).normalize();
            let glow = normal.dot(sun).max(0.);
            let rim = normal.dot(self.axes[2]).abs();
            let diffuse = 0.61 + 0.16 * (n.z / 0.065) + 0.21 * glow + 0.12 * rim;
            Vertex {
                pos: self.screen(p),
                z: p.z,
                diffuse,
                side: a,
            }
        })
    }
}
struct Segment {
    a: [Vertex; SIDES],
    b: [Vertex; SIDES],
    phase: f32,
}

fn triangle(
    rows: &mut [Pixel],
    top: usize,
    id: u32,
    points: [Vertex; 3],
    end: f32,
    phase: f32,
    cut: f32,
) {
    let [a, b, c] = points;
    let e = b.pos - a.pos;
    let f = c.pos - a.pos;
    let det = e.perp_dot(f);
    // Projected winding selects the face pointing toward the eye.
    if det <= 1e-7 {
        return;
    }
    let lo = a.pos.min(b.pos).min(c.pos);
    let hi = a.pos.max(b.pos).max(c.pos);
    let x0 = (lo.x as usize).min(WIDTH);
    let x1 = ((hi.x + 1.) as usize).min(WIDTH);
    let y0 = (lo.y as usize).max(top);
    let y1 = ((hi.y + 1.) as usize).min(top + rows.len() / WIDTH);
    if x0 >= x1 || y0 >= y1 {
        return;
    }
    let du = -f.perp() / det;
    let dv = e.perp() / det;
    for y in y0..y1 {
        let a0 = vec2(x0 as f32 + 0.5, y as f32 + 0.5) - a.pos;
        let row = &mut rows[(y - top) * WIDTH + x0..(y - top) * WIDTH + x1];
        for (x, px) in row.iter_mut().enumerate() {
            let u = du.dot(a0) + x as f32 * du.x;
            let v = dv.dot(a0) + x as f32 * dv.x;
            let w = 1. - u - v;
            if u.min(v).min(w) < -0.00001 {
                continue;
            }
            let z = w * a.z + u * b.z + v * c.z;
            if z <= px.z || z > cut {
                continue;
            }
            let side = w * a.side + u * b.side + v * c.side;
            let light = w * a.diffuse + u * b.diffuse + v * c.diffuse;
            let t = if end == 0. { u } else { 1. - u };
            let grain = (side * 39. + phase + 0.6 * t).sin() * 0.018;
            *px = Pixel {
                sample: id,
                t,
                z,
                light: light + grain - 0.105 / (1. + 64. * side * side),
            };
        }
    }
}

// Partition by scan bands so workers can depth-test independently,
// without a lock per fragment or a private framebuffer per worker.
pub fn raster(
    net: &Network,
    view: View,
    orbit: Orbit,
    cut: f32,
    ids: &mut Vec<usize>,
    map: &mut Vec<Pixel>,
) {
    let cam = Camera {
        axes: orbit.axes(),
        center: Vec2::from_array(view.center).extend(PLANE),
        scale: WIDTH as f32 / view.span()[0],
    };
    ids.clear();
    let [mut lo, mut hi] = [Vec2::splat(f32::MAX), Vec2::splat(f32::MIN)];
    for u in [-0.5, 0.5] {
        for v in [-0.5, 0.5] {
            for z in [0., 0.08] {
                let pt = cam.center.truncate() + vec2(u, v) * Vec2::from_array(view.span());
                let p = Vec2::from_array(orbit.unproject(view, pt.to_array(), z));
                lo = lo.min(p);
                hi = hi.max(p);
            }
        }
    }
    let first = index((lo - 0.035).to_array());
    let last = index((hi + 0.035).to_array());
    let screen = vec2(WIDTH as f32, HEIGHT as f32);
    let pad = cam.scale * 0.033;
    for y in first / W..=last / W {
        for x in first % W..=last % W {
            for &id in &net.bins[y * W + x] {
                let n = &net.nodes[id as usize];
                if n.links[1] == NONE || n.z > cut + 0.015 {
                    continue;
                }
                let pos = cam.screen(n.xyz());
                if pos.min_element() >= -pad && (pos - screen).max_element() <= pad {
                    ids.push(id as usize);
                }
            }
        }
    }
    let segments: Vec<_> = ids
        .par_iter()
        .map(|&id| {
            let j = net.nodes[id].links[1] as usize;
            Segment {
                a: cam.ring(net, id),
                b: cam.ring(net, j),
                phase: (id % 65536) as f32 * 0.6,
            }
        })
        .collect();
    let mut bands = vec![Vec::new(); HEIGHT.div_ceil(ROWS)];
    for (id, s) in segments.iter().enumerate() {
        let mut min = f32::MAX;
        let mut max = f32::MIN;
        for p in s.a.iter().chain(&s.b) {
            min = min.min(p.pos.y);
            max = max.max(p.pos.y);
        }
        if max < 0. || min >= HEIGHT as f32 {
            continue;
        }
        for band in &mut bands[min as usize / ROWS..=(max as usize).min(HEIGHT - 1) / ROWS] {
            band.push(id);
        }
    }
    let empty = Pixel {
        sample: NONE,
        t: 0.,
        z: 0.,
        light: 0.83,
    };
    map.resize(WIDTH * HEIGHT, empty);
    map.par_chunks_mut(ROWS * WIDTH)
        .enumerate()
        .for_each(|(j, rows)| {
            rows.fill(empty);
            for &id in &bands[j] {
                let seg = &segments[id];
                for k in 0..SIDES {
                    let l = (k + 1) % SIDES;
                    let [a, b, c, d] = [seg.a[k], seg.b[k], seg.a[l], seg.b[l]];
                    triangle(rows, ROWS * j, id as u32, [c, b, a], 0., seg.phase, cut);
                    triangle(rows, ROWS * j, id as u32, [b, c, d], 1., seg.phase, cut);
                }
            }
        });
    // Short-range occlusion from surrounding fibres in physical units.
    let depth: Vec<_> = map.iter().map(|p| p.z).collect();
    let r = (cam.scale * 0.005).round().max(1.) as usize;
    map.par_chunks_mut(WIDTH).enumerate().for_each(|(y, row)| {
        for (x, p) in row.iter_mut().enumerate() {
            let mut shade = 0.;
            for (a, b) in [
                (x.saturating_sub(r), y),
                ((x + r).min(WIDTH - 1), y),
                (x, y.saturating_sub(r)),
                (x, (y + r).min(HEIGHT - 1)),
            ] {
                shade += ((depth[b * WIDTH + a] - p.z) * 66.).clamp(0., 1.);
            }
            let q = cam.center.truncate()
                + vec2(x as f32 - WIDTH as f32 / 2., y as f32 - HEIGHT as f32 / 2.) / cam.scale;
            let world = Vec2::from_array(orbit.unproject(view, q.to_array(), p.z));
            let noise = super::microscope::noise(world.x * 1700., world.y * 1700.);
            p.light *= 1. - 0.07 * shade + 0.11 * noise;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tilted_camera_round_trip() {
        let v = crate::microscope::DEMO;
        for z in [0., 0.015, 0.063] {
            let p = vec3(v.center[0] + 0.1, v.center[1] - 0.03, z);
            let q = Orbit::OBLIQUE.project(v, p);
            let back = Orbit::OBLIQUE.unproject(v, q, z);
            assert!(p.truncate().distance(Vec2::from_array(back)) < 0.00001);
        }
    }
}
