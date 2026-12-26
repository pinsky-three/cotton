//! The microscope reprojects actual arclength samples for the visible area.
//! Geometry and lighting are cached independently of the evolving dyes.
use crate::{
    model::*,
    network::*,
    render::{self, Mode, WHITE, save},
    volume::{self, Orbit, PLANE, Pixel},
};
use glam::{Vec2, vec2};
use rayon::prelude::*;
use std::{io::Write, path::Path, time::Instant};

pub const WIDTH: usize = 1440;
pub const HEIGHT: usize = 960;
pub const START: f32 = 24.;
pub const MAX: f32 = 360.;
pub const DROP: f32 = 32.;
pub const DEMO: View = View {
    center: [9., 6.],
    zoom: 84.,
};
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub center: Point,
    pub zoom: f32,
}
impl View {
    pub fn min(self) -> Point {
        [
            self.center[0] - CENTER[0] / self.zoom,
            self.center[1] - CENTER[1] / self.zoom,
        ]
    }
    pub fn span(self) -> Point {
        SIZE.map(|d| d / self.zoom)
    }
    pub fn uv(self, p: Point) -> Point {
        let o = self.min();
        let span = self.span();
        [(p[0] - o[0]) / span[0], (p[1] - o[1]) / span[1]]
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Layer {
    Ink,
    Liquid,
    Wall,
    Fixed,
    Arrival,
}
pub const LAYERS: [(Layer, &str); 5] = [
    (Layer::Ink, "Ink"),
    (Layer::Liquid, "Film"),
    (Layer::Wall, "Wall"),
    (Layer::Fixed, "Fixed"),
    (Layer::Arrival, "Arrival"),
];

#[derive(Default)]
pub struct Lens {
    pub view: Option<View>,
    pub orbit: Orbit,
    pub cut: f32,
    ids: Vec<usize>,
    map: Vec<Pixel>,
    colors: Vec<[[f32; 3]; 2]>,
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
fn color(net: &Network, i: usize, layer: Layer) -> [f32; 3] {
    let s = net.state[i];
    let cap = net.nodes[i].capacity;
    let wet = s.film.volume() / cap;
    let wall = s.wall / (0.52 * cap);
    if layer == Layer::Ink {
        // One pL covers 1000 µm³. Divide by ribbon area (µm²) to
        // use exactly the same dye response as the sheet projection.
        let h = 1. / (PITCH * net.nodes[i].diameter);
        let ink = std::array::from_fn(|k| (s.film.color[k] + s.fixed[k]) * h);
        return render::reflectance(ink, s.film.volume() * h, 0., s.wall * h);
    }
    if layer == Layer::Arrival {
        return if let Some(step) = s.arrival {
            let f = (step as f32 * DT / 1.5).sqrt().min(1.);
            std::array::from_fn(|k| lerp([255., 210., 90.][k], [42., 153., 248.][k], f))
        } else {
            [40., 49., 58.]
        };
    }
    let v = match layer {
        Layer::Liquid => wet,
        Layer::Wall => wall,
        _ => s.fixed.iter().sum::<f32>() / cap,
    }
    .clamp(0., 1.)
    .sqrt();
    let palette = [
        [34., 44., 53.],
        [25., 119., 155.],
        [55., 215., 187.],
        [255., 222., 115.],
        [255., 253., 239.],
    ];
    let idx = ((v * 4.) as usize).min(3);
    std::array::from_fn(|k| lerp(palette[idx][k], palette[idx + 1][k], v * 4. - idx as f32))
}

pub(crate) fn noise(x: f32, y: f32) -> f32 {
    let hash = |x: u32, y: u32| {
        let mut v = x.wrapping_mul(0x1cba57a5) ^ y.wrapping_mul(0xf5b19019);
        v = (v ^ (v >> 15)).wrapping_mul(0x846ca68b);
        v as f32 / u32::MAX as f32 - 0.5
    };
    let col = |j| lerp(hash(x as u32, j), hash(x as u32 + 1, j), x.fract());
    lerp(col(y as u32), col(y as u32 + 1), y.fract())
}

impl Lens {
    pub fn sample(&self, net: &Network, p: Point) -> Option<usize> {
        let [u, v] = self.view?.uv(p);
        if !(0.0..1.).contains(&u) || !(0.0..1.).contains(&v) {
            return None;
        }
        let px = self.map[(v * HEIGHT as f32) as usize * WIDTH + (u * WIDTH as f32) as usize];
        let &i = self.ids.get(px.sample as usize)?;
        Some(if px.t > 0.5 {
            net.nodes[i].links[1] as usize
        } else {
            i
        })
    }
    pub fn point(&self, screen: Point) -> Point {
        let view = self.view.unwrap();
        let [u, v] = view.uv(screen);
        let z = if (0.0..1.).contains(&u) && (0.0..1.).contains(&v) {
            let z = self.map[(v * HEIGHT as f32) as usize * WIDTH + (u * WIDTH as f32) as usize].z;
            if z > 0. { z } else { PLANE }
        } else {
            PLANE
        };
        self.orbit.unproject(view, screen, z)
    }
    pub fn focus(&mut self, net: &Network, view: View) {
        self.orient(net, view, Orbit::default(), 0.08);
    }
    pub fn orient(&mut self, net: &Network, view: View, orbit: Orbit, cut: f32) {
        debug_assert!((START..=MAX).contains(&view.zoom));
        if self.view == Some(view) && self.orbit == orbit && self.cut == cut {
            return;
        }
        self.view = Some(view);
        self.orbit = orbit;
        self.cut = cut;
        volume::raster(net, view, orbit, cut, &mut self.ids, &mut self.map);
        self.colors.resize(self.ids.len(), [[0.; 3]; 2]);
    }
    pub fn paint(&mut self, sheet: &Sheet, layer: Layer, pixels: &mut Vec<u8>) {
        let net = sheet.network.as_ref().unwrap();
        for (slot, &i) in self.colors.iter_mut().zip(&self.ids) {
            *slot = [
                color(net, i, layer),
                color(net, net.nodes[i].links[1] as usize, layer),
            ];
        }
        pixels.resize(WIDTH * HEIGHT * 3, 0);
        if layer != Layer::Ink {
            for (rgb, p) in pixels.as_chunks_mut::<3>().0.iter_mut().zip(&self.map) {
                let [a, b] = self
                    .colors
                    .get(p.sample as usize)
                    .copied()
                    .unwrap_or([[19., 24., 27.]; 2]);
                for k in 0..3 {
                    rgb[k] = (lerp(a[k], b[k], p.t) * p.light + 0.5) as u8;
                }
            }
            return;
        }
        // Sample substrate at the world XY of the visible surface.
        let view = self.view.unwrap();
        let orbit = self.orbit;
        let detail = ((view.zoom - START) / 24.).clamp(0., 1.);
        let [w, h] = view.span();
        let [x, y] = view.min();
        let ground =
            |p: Point, z| Vec2::from_array(orbit.unproject(view, p, z)) / DX - Vec2::splat(0.5);
        let o = ground([x, y], 0.);
        let dx = (ground([x + w, y], 0.) - o) / WIDTH as f32;
        let dy = (ground([x, y + h], 0.) - o) / HEIGHT as f32;
        let dz = ground([x, y], 1.) - o;
        let margin = dx.abs() * WIDTH as f32 + dy.abs() * HEIGHT as f32 + dz.abs() * 0.08;
        let start = o.floor() - margin.ceil() - Vec2::splat(2.);
        let [nx, ny] = (margin.ceil() * 2. + Vec2::splat(6.))
            .as_uvec2()
            .to_array()
            .map(|v| v as usize);
        let grid: Vec<_> = (0..nx * ny)
            .into_par_iter()
            .map(|i| {
                let p = start + vec2((i % nx) as f32, (i / nx) as f32);
                if p.x < 0. || p.y < 0. || p.x >= W as f32 || p.y >= H as f32 {
                    return [159., 155., 148.];
                }
                let id = p.x as usize + p.y as usize * W;
                let background = render::shade(sheet.cells[id], Mode::Print);
                if detail >= 1. {
                    return background;
                }
                let mean = render::shade(sheet.sample(id), Mode::Print);
                std::array::from_fn(|k| lerp(mean[k], background[k], detail))
            })
            .collect();
        let origin = o - start + (dx + dy) * 0.5;
        pixels
            .par_chunks_mut(WIDTH * 3)
            .enumerate()
            .for_each(|(v, scan)| {
                let base = origin + dy * v as f32;
                for (u, rgb) in scan.as_chunks_mut::<3>().0.iter_mut().enumerate() {
                    let p = self.map[v * WIDTH + u];
                    let [a, b] = self
                        .colors
                        .get(p.sample as usize)
                        .copied()
                        .unwrap_or([WHITE; 2]);
                    let q = base + dx * u as f32 + dz * if p.sample == NONE { PLANE } else { p.z };
                    let i = q.y as usize * nx + q.x as usize;
                    let t = q.fract();
                    let light = lerp(1., p.light, 0.25 + 0.75 * detail);
                    for k in 0..3 {
                        let row = |j: usize| lerp(grid[j][k], grid[j + 1][k], t.x);
                        let ground = lerp(row(i), row(i + nx), t.y);
                        let local = lerp(a[k], b[k], p.t) / WHITE[k];
                        rgb[k] = (ground * lerp(1., local, detail) * light + 0.5) as u8;
                    }
                }
            });
    }
}

pub fn proof(dir: &Path) -> Result<(), Box<dyn std::error::Error>> {
    std::fs::create_dir_all(dir)?;
    let mut s = Sheet::with_network(137);
    let mut lens = Lens::default();
    let net = s.network.as_ref().unwrap();
    lens.focus(net, DEMO);
    let source = lens
        .sample(net, DEMO.center)
        .unwrap_or_else(|| net.nearest(DEMO.center));
    println!(
        "{} samples, {} contacts, source {} on strand {}",
        net.nodes.len(),
        net.bridges,
        source,
        net.nodes[source].strand
    );
    let mut pixels = vec![];
    let mut flux = std::io::BufWriter::new(std::fs::File::create(dir.join("flow.csv"))?);
    writeln!(
        flux,
        "ink,tick,source_node,destination_node,source_strand,destination_strand,contact,liquid_pl"
    )?;
    let mut csv = std::fs::File::create(dir.join("microdrop.csv"))?;
    writeln!(
        csv,
        "ink,ms,arrived_nodes,arrived_strands,fibre_film_pl,wall_pl,grid_liquid_pl,total_evaporated_pl,fibre_mobile_equiv_pl,fibre_fixed_equiv_pl,grid_colour_equiv_pl"
    )?;
    for pen in PENS {
        s.clear();
        s.microdrop(source, pen, DROP);
        for t in [1, 12, 60, 180, 480] {
            while s.ticks < t {
                s.tick();
                let g = s.network.as_ref().unwrap();
                if s.ticks <= 60 {
                    for tr in &g.transfers {
                        writeln!(
                            flux,
                            "{},{},{},{},{},{},{},{:.7}",
                            NAMES[pen.ink],
                            s.ticks,
                            tr.from,
                            tr.to,
                            g.nodes[tr.from as usize].strand,
                            g.nodes[tr.to as usize].strand,
                            tr.bridge,
                            tr.pl
                        )?;
                    }
                }
            }
            let net = s.network.as_ref().unwrap();
            let mut strands = std::collections::BTreeSet::new();
            let mut totals = [0f64; 4];
            for (n, a) in net.nodes.iter().zip(net.state.iter()) {
                if a.arrival.is_some() {
                    strands.insert(n.strand);
                }
                for (k, x) in [
                    a.film.volume(),
                    a.wall,
                    a.film.color[pen.ink],
                    a.fixed[pen.ink],
                ]
                .into_iter()
                .enumerate()
                {
                    totals[k] += x as f64;
                }
            }
            let loss = s.budget.evaporated.iter().sum::<f64>() * 1000.;
            let grid = s
                .cells
                .iter()
                .map(|c| (c.liquid() * PL_PER_UM) as f64)
                .sum::<f64>();
            let color = s
                .cells
                .iter()
                .map(|c| (c.color(pen.ink) * PL_PER_UM) as f64)
                .sum::<f64>();
            writeln!(
                csv,
                "{},{:.2},{},{},{:.6},{:.6},{grid:.6},{loss:.6},{:.6},{:.6},{color:.6}",
                NAMES[pen.ink],
                t as f32 * DT * 1000.,
                net.arrivals,
                strands.len(),
                totals[0],
                totals[1],
                totals[2],
                totals[3]
            )?;
            if t == 60 || (pen.ink == 1 && [1, 12, 180].contains(&t)) {
                for (layer, name) in LAYERS {
                    if (pen.ink != 1 || t != 60) && layer != Layer::Ink {
                        continue;
                    }
                    lens.paint(&s, layer, &mut pixels);
                    render::save_size(
                        &dir.join(format!(
                            "{}-{t:03}-{name}.png",
                            ["carbon", "indigo", "vermilion"][pen.ink]
                        )),
                        &pixels,
                        WIDTH,
                        HEIGHT,
                    )?;
                }
            }
        }
    }
    s.clear();
    // A real nib crossing a hairline. Same instant and position at both scales.
    s.stroke(HAIRLINE, [8.4, 5.6], [9.6, 6.4], 0.05);
    for _ in 0..25 {
        s.tick();
    }
    s.stroke(
        Pen {
            diameter: 0.19,
            flow: 50.,
            ..PENS[1]
        },
        [7.5, 6.07],
        [10.5, 6.07],
        0.085,
    );
    for t in [30, 55, 145] {
        while s.ticks < t {
            s.tick();
        }
        render::render(&s, Mode::Print, &mut pixels);
        save(&dir.join(format!("stroke-{t}-paper.png")), &pixels)?;
        lens.paint(&s, Layer::Ink, &mut pixels);
        render::save_size(
            &dir.join(format!("stroke-{t}-fibres.png")),
            &pixels,
            WIDTH,
            HEIGHT,
        )?;
        if t == 55 {
            let net = s.network.as_ref().unwrap();
            let start = Instant::now();
            lens.orient(net, DEMO, Orbit::OBLIQUE, 0.08);
            println!(
                "3D focus {:?}, {} visible segments",
                start.elapsed(),
                lens.ids.len()
            );
            lens.paint(&s, Layer::Ink, &mut pixels);
            render::save_size(&dir.join("stroke-3d.png"), &pixels, WIDTH, HEIGHT)?;
            lens.orient(net, DEMO, Orbit::OBLIQUE, 0.032);
            lens.paint(&s, Layer::Ink, &mut pixels);
            render::save_size(&dir.join("stroke-section.png"), &pixels, WIDTH, HEIGHT)?;
            lens.focus(net, DEMO);
        }
    }
    s.clear();
    // Include an ordinary moving nib in the timing, with an already
    // focused lens. The window texture upload and UI are separate costs.
    lens.orient(s.network.as_ref().unwrap(), DEMO, Orbit::OBLIQUE, 0.08);
    s.network.as_mut().unwrap().track(true);
    let mut peak = 0;
    let mut particles = 0;
    let start = Instant::now();
    for frame in 0..60 {
        for j in 0..2 {
            let n = frame * 2 + j;
            if n < 40 {
                let x = 5. + n as f32 * 0.2;
                s.stroke(PENS[1], [x, 6.], [x + 0.2, 6.], DT);
            }
            s.tick();
            peak = peak.max(s.network.as_ref().unwrap().active_count());
            particles = particles.max(s.network.as_ref().unwrap().tracers.particles.len());
        }
        lens.paint(&s, Layer::Ink, &mut pixels);
    }
    let net = s.network.as_ref().unwrap();
    println!(
        "Peak {peak} active, {particles} tracer particles, {} allocated, projected pivot {:?}, hit {:?}",
        net.state.allocated(),
        lens.orbit.project(DEMO, net.nodes[source].xyz()),
        lens.point(DEMO.center)
    );
    println!(
        "8 mm fountain stroke, 120 ticks + 60 microscope frames in {:?} (excluding window presentation)",
        start.elapsed()
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn microscope_sees_real_nib_dose_and_camera_is_passive() {
        let mut sheet = Sheet::with_network(137);
        let mut lens = Lens::default();
        let mut pixels = vec![];
        let mut frame = |s: &Sheet, view| {
            let net = s.network.as_ref().unwrap();
            lens.focus(net, view);
            lens.paint(s, Layer::Ink, &mut pixels);
            pixels.clone()
        };
        let dry = frame(&sheet, DEMO);
        sheet.stroke(PENS[1], [8.8, 6.], [9.2, 6.], DT);
        for _ in 0..10 {
            sheet.tick();
        }
        let wet = frame(&sheet, DEMO);
        assert_ne!(wet, dry);
        let _ = frame(
            &sheet,
            View {
                center: [0.05, 0.035],
                zoom: MAX,
            },
        );
        assert_eq!(frame(&sheet, DEMO), wet);

        let net = sheet.network.as_ref().unwrap();
        lens.orient(net, DEMO, Orbit::OBLIQUE, 0.08);
        lens.paint(&sheet, Layer::Ink, &mut pixels);
        assert_ne!(pixels, wet);
        lens.orient(net, DEMO, Orbit::OBLIQUE, 0.025);
        assert!(lens.map.iter().all(|p| p.z <= 0.025));
        assert!(lens.map.iter().any(|p| p.z > 0.));
        lens.focus(net, DEMO);
        lens.paint(&sheet, Layer::Ink, &mut pixels);
        assert_eq!(pixels, wet);
        let net = sheet.network.as_ref().unwrap();
        assert!(net.arrivals > 0);
        let supplied = sheet.budget.supplied[0] * 1000.;
        let remaining = net
            .state
            .iter()
            .map(|s| (s.film.water + s.wall) as f64)
            .sum::<f64>();
        let grid = sheet
            .cells
            .iter()
            .map(|c| (c.liquid() * PL_PER_UM) as f64)
            .sum::<f64>();
        assert!(remaining > 0. && grid > 0.);
        assert!((supplied - sheet.budget.evaporated[0] * 1000. - grid - remaining).abs() < 0.001);
    }
}
