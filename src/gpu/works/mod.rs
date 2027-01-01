//! Full-sheet ink proofs. Geometry uses a 2656-unit-wide coordinate system.
use super::proof_device;
pub(super) mod animation;
pub use animation::{animate, frames, views};
mod contracorriente;
pub(super) use contracorriente::{Family, Mapping};
mod edition;
pub(super) use edition::save_drawing;
pub use edition::{export, export_studies};
mod replay;
use glam::Vec2;
use std::{io::BufWriter, path::Path};
use wgpu::{
    util::{BufferInitDescriptor, DeviceExt},
    *,
};

pub(super) const W: f32 = 2656.;
const TILE: usize = 32;
const NX: usize = (W as usize).div_ceil(TILE);
const NY: usize = 119;
const ROWS: u32 = 512;

#[derive(Clone, Copy)]
pub(super) struct Piece {
    pub name: &'static str,
    size: [u32; 2],
    dpi: u32,
    source: Source,
}
#[derive(Clone, Copy)]
enum Source {
    Recipe(&'static str),
    Contracorriente(Mapping),
}
pub(super) const CONTRACORRIENTE: usize = 2;
pub(super) const PIECES: [Piece; 3] = [
    Piece {
        name: "bands",
        size: [13792, 19672],
        dpi: 2400,
        source: Source::Recipe(include_str!("bands.plot")),
    },
    Piece {
        name: "contours",
        size: [6908, 9884],
        dpi: 1200,
        source: Source::Recipe(include_str!("contours.plot")),
    },
    Piece {
        name: "contracorriente",
        size: [7086, 7086],
        dpi: 1200,
        source: Source::Contracorriente(Mapping::ORIGINAL),
    },
];
struct Mark {
    layer: u8,
    ink: u32,
    width: f32,
    points: Vec<Vec2>,
}
impl Piece {
    pub(super) fn extent(&self) -> Vec2 {
        Vec2::new(W, self.size[1] as f32 * W / self.size[0] as f32)
    }
    pub(super) fn mm(&self) -> f32 {
        self.size[0] as f32 * 25.4 / (self.dpi as f32 * W)
    }
    pub(super) fn generated(&self) -> bool {
        self.mapping().is_some()
    }
    fn mapping(&self) -> Option<Mapping> {
        match self.source {
            Source::Recipe(_) => None,
            Source::Contracorriente(map) => Some(map),
        }
    }
    pub(super) fn with_mapping(mut self, map: Mapping) -> Self {
        if self.generated() {
            self.source = Source::Contracorriente(map);
            self.name = map.family.slug();
        }
        self
    }
    fn marks(&self) -> Vec<Mark> {
        let paths = match self.source {
            Source::Recipe(paths) => paths,
            Source::Contracorriente(map) => return contracorriente::generate(map),
        };
        let mut marks = vec![];
        for line in paths
            .lines()
            .map(str::trim)
            .filter(|s| !s.starts_with('#') && !s.is_empty())
        {
            let mut fields = line.split_whitespace();
            let ink = u32::from_str_radix(fields.next().unwrap(), 16).unwrap();
            let width = fields.next().unwrap().parse::<f32>().unwrap();
            let mut points = vec![];
            for chain in fields {
                let smooth = chain.starts_with('~');
                let xy: Vec<Vec2> = chain
                    .trim_start_matches('~')
                    .split('/')
                    .map(|p| {
                        let (x, y) = p.split_once(',').unwrap();
                        Vec2::new(x.parse().unwrap(), y.parse().unwrap())
                    })
                    .collect();
                points.push(xy[0]);
                for i in 1..xy.len() {
                    let (a, b) = (xy[i - 1], xy[i]);
                    if smooth {
                        // Hermite interpolation with tangents limited by local chord length.
                        let d = a.distance(b);
                        let u = (b - xy[i.saturating_sub(2)]).normalize_or_zero() * d;
                        let v = (xy[(i + 1).min(xy.len() - 1)] - a).normalize_or_zero() * d;
                        let steps = (d / 14.).ceil() as usize;
                        for j in 1..steps {
                            let t = j as f32 / steps as f32;
                            points.push(
                                a.lerp(b, t * t * (3. - 2. * t))
                                    + t * (1. - t) * ((1. - t) * u - t * v),
                            );
                        }
                    }
                    points.push(b);
                }
            }
            assert!(points.len() >= 2, "{line}");
            if width == 0. {
                points.push(points[0]);
            }
            points.dedup();
            marks.push(Mark {
                layer: 0,
                ink,
                width,
                points,
            });
        }
        marks
    }
}

// A bin holds only local strokes and the edges needed for a rightward
// crossing test. Mark order is also overprint order.
#[derive(Default)]
struct Bins {
    tiles: Vec<[u32; 2]>,
    spans: Vec<[u32; 4]>,
    edges: Vec<[f32; 8]>,
    passes: Vec<[f32; 4]>,
}
impl Bins {
    fn new(marks: &[Mark]) -> Self {
        let mut bins = Self::default();
        let mut lists = vec![vec![]; NX * NY];
        for (m, motion) in marks.iter().zip(animation::schedule(marks)) {
            let base = bins.passes.len() as f32;
            if m.width == 0. {
                bins.passes.extend_from_slice(&motion.intervals);
            }
            let pad = 8. + m.width * 0.7;
            let lo = m.points.iter().copied().reduce(Vec2::min).unwrap() - pad;
            let hi = m.points.iter().copied().reduce(Vec2::max).unwrap() + pad;
            for y in lo.y as usize / TILE..=(hi.y as usize / TILE).min(NY - 1) {
                let row = (y * TILE) as f32;
                let edges: Vec<_> = m
                    .points
                    .windows(2)
                    .enumerate()
                    .filter(|(_, e)| {
                        e[0].y.max(e[1].y) >= row - pad
                            && e[0].y.min(e[1].y) <= row + TILE as f32 + pad
                    })
                    .collect();
                for x in lo.x as usize / TILE..=(hi.x as usize / TILE).min(NX - 1) {
                    let col = (x * TILE) as f32;
                    let start = bins.edges.len() as u32;
                    for &(index, e) in &edges {
                        let (a, b) = (e[0], e[1]);
                        if a.x.max(b.x) < col - pad
                            || (m.width > 0. && a.x.min(b.x) > col + TILE as f32 + pad)
                        {
                            continue;
                        }
                        let [start_t, end_t, offset, _] = if m.width == 0. {
                            [
                                motion.intervals[0][0],
                                motion.intervals.last().unwrap()[1],
                                base,
                                0.,
                            ]
                        } else {
                            motion.intervals[index]
                        };
                        bins.edges
                            .push([a.x, a.y, b.x, b.y, start_t, end_t, offset, 0.]);
                    }
                    let end = bins.edges.len() as u32;
                    if start != end {
                        lists[y * NX + x].push([start, end, m.ink, m.width.to_bits()]);
                    }
                }
            }
        }
        // A storage binding needs at least one element even for line-only prints.
        if bins.passes.is_empty() {
            bins.passes.push([0.; 4]);
        }
        for list in lists {
            let start = bins.spans.len() as u32;
            bins.spans.extend(list);
            bins.tiles.push([start, bins.spans.len() as u32]);
        }
        if bins.edges.is_empty() {
            bins.spans.push([0; 4]);
            bins.edges.push([0.; 8]);
        }
        bins
    }
}
pub(super) struct Print {
    pub(super) progress: f32,
    pub(super) ivory: bool,
    pipeline: ComputePipeline,
    bind: BindGroup,
    mapping: Option<Mapping>,
    params: Buffer,
    pub(super) out: Buffer,
}
impl Print {
    pub(super) fn new(d: &Device, piece: &Piece, width: u32, rows: u32) -> Self {
        let marks = piece.marks();
        let bins = Bins::new(&marks);
        println!(
            "{} · {} marks · {} segments",
            piece.name,
            marks.len(),
            marks.iter().map(|m| m.points.len() - 1).sum::<usize>()
        );
        let shader = d.create_shader_module(ShaderModuleDescriptor {
            label: Some("Dry cotton"),
            source: ShaderSource::Wgsl(
                concat!(
                    include_str!("../cotton.wgsl"),
                    "\n",
                    include_str!("print.wgsl")
                )
                .into(),
            ),
        });
        let pipeline = d.create_compute_pipeline(&ComputePipelineDescriptor {
            layout: None,
            label: None,
            module: &shader,
            entry_point: Some("print_sheet"),
            compilation_options: Default::default(),
            cache: None,
        });
        let params = d.create_buffer(&BufferDescriptor {
            label: None,
            size: 48,
            usage: BufferUsages::COPY_DST | BufferUsages::UNIFORM,
            mapped_at_creation: false,
        });
        let out = d.create_buffer(&BufferDescriptor {
            label: None,
            size: u64::from(width * rows * 4),
            usage: BufferUsages::STORAGE | BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let bind = Self::bind_geometry(d, &pipeline, &params, &out, &bins);
        Self {
            progress: 1.,
            ivory: piece.generated(),
            pipeline,
            bind,
            mapping: piece.mapping(),
            params,
            out,
        }
    }
    // Keep the compiled shader, viewport and output texture alive through a
    // slider drag. A bind group owns its geometry until the GPU is done with it.
    pub(super) fn update_geometry(&mut self, d: &Device, piece: &Piece) {
        if self.mapping != piece.mapping() {
            let bins = Bins::new(&piece.marks());
            self.bind = Self::bind_geometry(d, &self.pipeline, &self.params, &self.out, &bins);
            self.mapping = piece.mapping();
        }
    }
    fn bind_geometry(
        d: &Device,
        pipeline: &ComputePipeline,
        params: &Buffer,
        out: &Buffer,
        bins: &Bins,
    ) -> BindGroup {
        let store = |data| {
            d.create_buffer_init(&BufferInitDescriptor {
                label: None,
                contents: data,
                usage: BufferUsages::STORAGE,
            })
        };
        let tiles = store(bytemuck::cast_slice(&bins.tiles));
        let spans = store(bytemuck::cast_slice(&bins.spans));
        let edges = store(bytemuck::cast_slice(&bins.edges));
        let passes = store(bytemuck::cast_slice(&bins.passes));
        let entries: Vec<_> = [params, &tiles, &spans, &edges, out, &passes]
            .into_iter()
            .enumerate()
            .map(|(i, b)| BindGroupEntry {
                binding: i as u32,
                resource: b.as_entire_binding(),
            })
            .collect();
        d.create_bind_group(&BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &entries,
        })
    }
    pub(super) fn draw(
        &self,
        q: &Queue,
        enc: &mut CommandEncoder,
        piece: &Piece,
        size: [u32; 2],
        origin: Vec2,
        step: Vec2,
    ) {
        let [w, h] = size;
        let params = [
            w as f32,
            h as f32,
            step.x,
            piece.mm(),
            origin.x,
            origin.y,
            step.y,
            piece.extent().y,
            piece.dpi as f32,
            self.progress,
            animation::PITCH,
            self.ivory as u8 as f32,
        ];
        q.write_buffer(&self.params, 0, bytemuck::cast_slice(&params));
        let mut pass = enc.begin_compute_pass(&Default::default());
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.bind, &[]);
        pass.dispatch_workgroups(w.div_ceil(8), h.div_ceil(8), 1);
    }
}

fn studies() -> impl Iterator<Item = Piece> {
    Family::ALL
        .into_iter()
        .skip(1)
        .map(|family| PIECES[CONTRACORRIENTE].with_mapping(family.preset()))
}

pub fn proof(dir: &Path, native: bool) -> Result<(), Box<dyn std::error::Error>> {
    std::fs::create_dir_all(dir)?;
    let (d, q) = proof_device()?;
    for piece in PIECES.into_iter().chain(studies()) {
        print_png(&d, &q, dir, &piece, native, piece.generated())?;
    }
    Ok(())
}
fn print_png(
    d: &Device,
    q: &Queue,
    dir: &Path,
    piece: &Piece,
    native: bool,
    ivory: bool,
) -> Result<(), Box<dyn std::error::Error>> {
    let size = if native {
        piece.size
    } else {
        piece.extent().round().as_uvec2().to_array()
    };
    let mut print = Print::new(d, piece, size[0], ROWS);
    print.ivory = ivory;
    let name = if native {
        piece.name.to_owned()
    } else {
        format!("{}-preview", piece.name)
    };
    render_png(
        d,
        q,
        &dir.join(format!("{name}.png")),
        piece,
        &mut print,
        size,
    )
}

fn render_png(
    d: &Device,
    q: &Queue,
    path: &Path,
    piece: &Piece,
    print: &mut Print,
    [w, h]: [u32; 2],
) -> Result<(), Box<dyn std::error::Error>> {
    use std::io::Write;
    let mut png = png::Encoder::new(BufWriter::new(std::fs::File::create(path)?), w, h);
    png.set_color(png::ColorType::Rgb);
    png.set_compression(png::Compression::Fast);
    let ppm = (w as f32 * 1000. / (W * piece.mm())).round() as u32;
    png.set_pixel_dims(Some(png::PixelDimensions {
        xppu: ppm,
        yppu: ppm,
        unit: png::Unit::Meter,
    }));
    png.set_source_srgb(png::SrgbRenderingIntent::Perceptual);
    let mut writer = png.write_header()?;
    let mut stream = writer.stream_writer_with_size(1 << 20)?;
    let staging = d.create_buffer(&BufferDescriptor {
        label: None,
        size: u64::from(w * ROWS * 4),
        usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut row = Vec::with_capacity((w * 3) as usize);
    let step = W / w as f32;
    for y in (0..h).step_by(ROWS as usize) {
        let rows = ROWS.min(h - y);
        let mut enc = d.create_command_encoder(&Default::default());
        print.draw(
            q,
            &mut enc,
            piece,
            [w, rows],
            Vec2::new(0., y as f32 * step),
            Vec2::splat(step),
        );
        let bytes = u64::from(4 * w * rows);
        enc.copy_buffer_to_buffer(&print.out, 0, &staging, 0, bytes);
        q.submit([enc.finish()]);
        let slice = staging.slice(..bytes);
        slice.map_async(MapMode::Read, |r| r.unwrap());
        d.poll(PollType::wait_indefinitely())?;
        for line in slice.get_mapped_range().chunks_exact(w as usize * 4) {
            row.clear();
            for px in line.as_chunks::<4>().0 {
                row.extend_from_slice(&px[..3]);
            }
            stream.write_all(&row)?;
        }
        staging.unmap();
    }
    stream.finish()?;
    writer.finish()?;
    println!("{} × {} · {}", w, h, path.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires a GPU"]
    fn live_slider_sweep() {
        let (d, q) = proof_device().unwrap();
        let original = PIECES[CONTRACORRIENTE];
        let (w, h) = (crate::gpu::WIDTH, crate::gpu::HEIGHT + crate::gpu::SECTION);
        let mut print = Print::new(&d, &original, w, h);
        for family in Family::ALL {
            let mut cpu = std::time::Duration::ZERO;
            let mut elapsed = std::time::Duration::ZERO;
            for frame in 0..=60 {
                let start = std::time::Instant::now();
                let piece = original.with_mapping(Mapping {
                    real: (frame as f32 - 30.) * 0.024,
                    ..family.preset()
                });
                print.update_geometry(&d, &piece);
                let built = start.elapsed();
                let mut enc = d.create_command_encoder(&Default::default());
                print.draw(
                    &q,
                    &mut enc,
                    &piece,
                    [w, h],
                    Vec2::new(-450., -20.),
                    Vec2::new(3556. / w as f32, 2696. / h as f32),
                );
                q.submit([enc.finish()]);
                d.poll(PollType::wait_indefinitely()).unwrap();
                if frame != 0 {
                    cpu += built;
                    elapsed += start.elapsed();
                }
            }
            println!(
                "{family:?} · mean geometry {:?}, complete frame with GPU wait {:?}",
                cpu / 60,
                elapsed / 60
            );
        }
    }
}
