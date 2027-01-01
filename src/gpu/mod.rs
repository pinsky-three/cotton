//! Full-thickness GPU solver and rendering. The window and reproducible
//! offscreen checks use the same kernels, bindings and device-side state.
use crate::model::*;
use bytemuck::{Pod, Zeroable};
use std::{collections::HashMap, io::Write, path::Path};
use wgpu::*;
pub mod scan;
pub mod studio;
pub mod works;
pub const WIDTH: u32 = 4096;
pub const HEIGHT: u32 = 2048;
pub const SECTION: u32 = 864;
pub const LAYERS: usize = 32;
// Orthographic width at the paper's aspect ratio, with a small border.
const FIT_SPAN: f32 = SIZE[0] * 1.045;
const SECTION_ASPECT: f32 = 7.5;
const NODES: u64 = (W * H * LAYERS) as u64;
const OUTPUT: u64 = WIDTH as u64 * (HEIGHT + SECTION) as u64 * 4;
// Keep the ray-traced microscope at its original sample budget.
const fn frame_size(micro: bool, section: bool) -> [u32; 4] {
    let scale = if micro { 2 } else { 1 };
    [
        0,
        WIDTH / scale,
        HEIGHT / scale,
        if section { SECTION / scale } else { 0 },
    ]
}
const LIMIT: usize = W * H;
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable, Debug)]
pub struct Controls {
    pub stock: [f32; 4],
    pub frame: [u32; 4],
    pub camera: [f32; 4],
    pub horiz: [f32; 4],
    pub vert: [f32; 4],
    pub probe: [f32; 4],
    pub light: [f32; 4],
    pub view: [f32; 4],
    pub sheet_offset: [f32; 4],
}
impl Default for Controls {
    fn default() -> Self {
        Self {
            stock: [500., 0.65, 0.5, 0.75],
            frame: frame_size(false, true),
            camera: [CENTER[0], CENTER[1], FIT_SPAN, 0.],
            horiz: [1., 0., 0., 0.],
            vert: [0., 1., 0., 0.],
            probe: [18., 12., 2.4, 1.],
            light: [-0.46, -0.54, 0.7, 0.25],
            view: [2., 0., 0., 0.],
            sheet_offset: [0.; 4],
        }
    }
}
#[repr(C)]
#[derive(Clone, Copy, Default, Pod, Zeroable)]
pub struct Dose {
    id: [u32; 4],
    ink: [f32; 8],
}
#[derive(Default)]
pub struct Brush {
    pub drops: HashMap<u32, Dose>,
}
impl Brush {
    pub fn add(&mut self, i: u32, pen: Pen, q: f32, exact: bool) {
        let d = self.drops.entry(i).or_default();
        d.id = [i, exact as u32, 0, 0];
        d.ink[pen.alcohol() as usize] += q;
        scan::colour(&mut d.ink, pen.ink, q * pen.strength);
    }
    pub fn stroke(&mut self, pen: Pen, a: Point, b: Point, dt: f32) {
        let d = glam::Vec2::from_array(b) - glam::Vec2::from_array(a);
        let steps = (d.length() / (DX * 0.65)).ceil().max(1.) as usize;
        let rx = pen.diameter * 0.5 / DX;
        let ry = rx * [1., 0.74, 0.33][pen.tip];
        let (sn, cs) = pen.angle.to_radians().sin_cos();
        let r = rx.ceil() as i32 + 2;
        let mut weights = vec![];
        for k in 0..steps {
            let pt = (glam::Vec2::from_array(a) + d * ((k as f32 + 0.5) / steps as f32)) / DX - 0.5;
            weights.clear();
            let mut sum = 0.;
            for y in pt.y as i32 - r..=pt.y as i32 + r {
                for x in pt.x as i32 - r..=pt.x as i32 + r {
                    let (u, v) = (x as f32 - pt.x, y as f32 - pt.y);
                    let (xx, yy) = ((cs * u + sn * v) / rx, (cs * v - sn * u) / ry);
                    let radius = if pen.tip == 2 {
                        (xx.powi(4) + yy.powi(4)).sqrt().sqrt()
                    } else {
                        (xx * xx + yy * yy).sqrt()
                    };
                    let w = ((1. - radius) * ry + 0.5).clamp(0., 1.);
                    sum += w;
                    if w > 0. && (0..W as i32).contains(&x) && (0..H as i32).contains(&y) {
                        weights.push((y as u32 * W as u32 + x as u32, w));
                    }
                }
            }
            let dose = pen.flow * dt / (steps as f32 * AREA * sum.max(1e-8));
            for &(i, w) in &weights {
                self.add(i, pen, dose * w, false);
            }
        }
    }
    pub fn take(&mut self) -> Vec<Dose> {
        self.drops.drain().map(|(_, d)| d).collect()
    }
}

struct Engine {
    bind: [BindGroup; 2],
    phase: usize,
    cached: Option<Controls>,
    pending: Controls,
    params: Buffer,
    ink: [Buffer; 2],
    fixed: Buffer,
    tiles: [Buffer; 2],
    doses: Buffer,
    out: Buffer,
    args: Buffer,
    deposit: ComputePipeline,
    step: ComputePipeline,
    flatten: ComputePipeline,
    draw: ComputePipeline,
    audit: ComputePipeline,
}
impl Engine {
    fn new(device: &Device, q: &Queue) -> Self {
        let bytes = NODES * 32;
        eprintln!(
            "Cotton GPU · {NODES} sites · max storage binding {} MiB",
            device.limits().max_storage_buffer_binding_size / 1048576
        );
        assert!(
            device.limits().max_storage_buffer_binding_size as u64 >= bytes,
            "GPU binding limit too small. Run --cpu for the original model."
        );
        let buffer = |label, size, usage| {
            device.create_buffer(&BufferDescriptor {
                label: Some(label),
                size,
                usage,
                mapped_at_creation: false,
            })
        };
        let usage = BufferUsages::STORAGE | BufferUsages::COPY_DST;
        let params = buffer(
            "scene",
            std::mem::size_of::<Controls>() as u64,
            BufferUsages::UNIFORM | BufferUsages::COPY_DST,
        );
        let ink = std::array::from_fn(|_| buffer("solvent and mobile colour", bytes, usage));
        let fixed = buffer("wall and retained colour", bytes, usage);
        let fibres = buffer("cotton geometry", NODES * 8, usage);
        let tiles = std::array::from_fn(|_| {
            buffer(
                "active columns",
                12 + 15000 * 8,
                usage | BufferUsages::COPY_SRC,
            )
        });
        let args = buffer(
            "indirect dispatch",
            12,
            BufferUsages::INDIRECT | BufferUsages::COPY_DST,
        );
        let doses = buffer("nib", LIMIT as u64 * 48, usage);
        let [_, lens_width, lens_height, lens_section] = frame_size(true, true);
        let rays = (WIDTH * SECTION).max(lens_width * (lens_height + lens_section));
        let out = buffer(
            "viewport",
            // RGBA, flattened sheet and dirty flags, then four words per
            // ray. Desk mode only needs rays for the section.
            OUTPUT + 4 * (960000 + 15000) + 16 * u64::from(rays),
            usage | BufferUsages::COPY_SRC,
        );
        let entries: Vec<_> = (0..9)
            .map(|i| BindGroupLayoutEntry {
                binding: i,
                visibility: ShaderStages::COMPUTE,
                ty: BindingType::Buffer {
                    ty: if i == 0 {
                        BufferBindingType::Uniform
                    } else {
                        BufferBindingType::Storage { read_only: i == 7 }
                    },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            })
            .collect();
        let group = device.create_bind_group_layout(&BindGroupLayoutDescriptor {
            label: None,
            entries: &entries,
        });
        let layout = device.create_pipeline_layout(&PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[&group],
            push_constant_ranges: &[],
        });
        let bind = std::array::from_fn(|i| {
            let resources = [
                &params,
                &ink[i],
                &ink[1 - i],
                &fixed,
                &fibres,
                &tiles[i],
                &tiles[1 - i],
                &doses,
                &out,
            ];
            let entries: Vec<_> = resources
                .iter()
                .enumerate()
                .map(|(k, b)| BindGroupEntry {
                    binding: k as u32,
                    resource: b.as_entire_binding(),
                })
                .collect();
            device.create_bind_group(&BindGroupDescriptor {
                label: None,
                layout: &group,
                entries: &entries,
            })
        });
        let module = device.create_shader_module(ShaderModuleDescriptor {
            label: Some("Cotton"),
            source: ShaderSource::Wgsl(
                format!(
                    "const IMAGE = {}u;\n{}\n{}\n{}",
                    OUTPUT / 4,
                    include_str!("cotton.wgsl"),
                    include_str!("transport.wgsl"),
                    include_str!("scene.wgsl")
                )
                .into(),
            ),
        });
        let pipeline = |entry| {
            device.create_compute_pipeline(&ComputePipelineDescriptor {
                label: Some(entry),
                layout: Some(&layout),
                module: &module,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                cache: None,
            })
        };
        let weave = pipeline("weave");
        let mut engine = Self {
            bind,
            phase: 0,
            cached: None,
            pending: Controls::default(),
            params,
            ink,
            fixed,
            tiles,
            doses,
            out,
            args,
            step: pipeline("transport"),
            flatten: pipeline("flatten"),
            deposit: pipeline("deposit"),
            draw: pipeline("scene"),
            audit: pipeline("audit"),
        };
        let mut enc = device.create_command_encoder(&Default::default());
        q.write_buffer(
            &engine.args,
            0,
            bytemuck::cast_slice(&[0u32, LAYERS as u32, 1]),
        );
        engine.clear(&mut enc);
        engine.dispatch(&mut enc, &weave, Some([150, 100, LAYERS as u32]));
        q.submit([enc.finish()]);
        engine
    }
    fn clear(&mut self, enc: &mut CommandEncoder) {
        self.cached = None;
        enc.clear_buffer(&self.out, 0, None);
        for b in self.ink.iter().chain(&self.tiles).chain([&self.fixed]) {
            enc.clear_buffer(b, 0, None);
        }
    }
    fn dispatch(&self, enc: &mut CommandEncoder, pipe: &ComputePipeline, groups: Option<[u32; 3]>) {
        let mut pass = enc.begin_compute_pass(&ComputePassDescriptor::default());
        pass.set_pipeline(pipe);
        pass.set_bind_group(0, &self.bind[self.phase], &[]);
        if let Some([x, y, z]) = groups {
            pass.dispatch_workgroups(x, y, z);
        } else {
            pass.dispatch_workgroups_indirect(&self.args, 0);
        }
    }
    fn encode(
        &mut self,
        enc: &mut CommandEncoder,
        q: &Queue,
        mut params: Controls,
        doses: &[Dose],
        ticks: u32,
    ) {
        // Cache only geometric ray hits. Changing chemistry or lighting
        // still samples and shades the latest ink on every visible fibre.
        if let Some(old) = self
            .cached
            .filter(|c| c.stock[0] == params.stock[0] && c.frame == params.frame)
        {
            params.view[2] = (old.camera == params.camera
                && old.horiz == params.horiz
                && old.vert[..3] == params.vert[..3]
                && old.view[0] == params.view[0]) as u8 as f32;
            params.view[3] = (old.probe[..3] == params.probe[..3]) as u8 as f32;
        }
        self.pending = params;
        params.frame[0] = doses.len() as u32;
        q.write_buffer(&self.params, 0, bytemuck::bytes_of(&params));
        if !doses.is_empty() {
            q.write_buffer(&self.doses, 0, bytemuck::cast_slice(doses));
            self.dispatch(
                enc,
                &self.deposit,
                Some([(doses.len() as u32).div_ceil(64), 1, 1]),
            );
        }
        for _ in 0..ticks {
            enc.copy_buffer_to_buffer(&self.tiles[self.phase], 0, &self.args, 0, 4);
            enc.clear_buffer(&self.tiles[1 - self.phase], 0, None);
            self.dispatch(enc, &self.step, None);
            self.phase = 1 - self.phase;
        }
    }
    fn render(&mut self, enc: &mut CommandEncoder) {
        let [_, width, height, section] = self.pending.frame;
        self.cached = Some(self.pending);
        self.dispatch(enc, &self.flatten, Some([150, 100, 1]));
        enc.clear_buffer(&self.out, OUTPUT + 4 * 960000, Some(4 * 15000));
        self.dispatch(
            enc,
            &self.draw,
            Some([width / 8, (height + section) / 8, 1]),
        );
    }
    fn read(&self, d: &Device, q: &Queue, mut enc: CommandEncoder, bytes: u64) -> Vec<u8> {
        let staging = d.create_buffer(&BufferDescriptor {
            label: None,
            size: bytes,
            usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        enc.copy_buffer_to_buffer(&self.out, 0, &staging, 0, bytes);
        q.submit([enc.finish()]);
        staging.slice(..).map_async(MapMode::Read, |r| r.unwrap());
        d.poll(PollType::wait_indefinitely()).unwrap();
        staging.slice(..).get_mapped_range().to_vec()
    }
}
fn proof_device() -> Result<(Device, Queue), Box<dyn std::error::Error>> {
    let instance = Instance::default();
    let adapter = futures_lite::future::block_on(
        instance.request_adapter(&RequestAdapterOptions::default()),
    )?;
    println!("{:?}", adapter.get_info());
    let (d, q) = futures_lite::future::block_on(adapter.request_device(&DeviceDescriptor {
        required_limits: adapter.limits(),
        ..Default::default()
    }))?;
    Ok((d, q))
}
pub fn proof(dir: &Path) -> Result<(), Box<dyn std::error::Error>> {
    std::fs::create_dir_all(dir)?;
    let (d, q) = proof_device()?;
    let mut engine = Engine::new(&d, &q);
    let mut csv = std::io::BufWriter::new(std::fs::File::create(dir.join("depth.csv"))?);
    writeln!(
        csv,
        "trial,ticks,layer,nominal_depth_um,water_nl,alcohol_nl,carbon_eq_nl,indigo_eq_nl,vermilion_eq_nl,cyan_eq_nl,ochre_eq_nl,crimson_eq_nl,evaporated_nl"
    )?;
    for trial in ["fountain", "marker", "edges"] {
        let mut controls = Controls::default();
        let mut brush = Brush::default();
        match trial {
            "fountain" => brush.stroke(PENS[1], [17., 9.], [19., 15.], 0.42),
            "marker" => brush.stroke(PENS[2], CENTER, CENTER, 0.6),
            _ => {
                // Boundary, corner and tile seams. Exercise all six colours.
                for (ink, id) in [
                    0,
                    W - 1,
                    W * H - 1,
                    W * (H - 1),
                    W * 399 + 599,
                    W * 400 + 600,
                ]
                .into_iter()
                .enumerate()
                {
                    brush.add(id as u32, Pen { ink, ..PENS[0] }, 1. / AREA, true);
                }
            }
        }
        let mut initial = None;
        let mut elapsed = 0;
        for t in [1, 24, 120, 480, 1200] {
            let start = std::time::Instant::now();
            let mut enc = d.create_command_encoder(&Default::default());
            if elapsed == 0 {
                engine.clear(&mut enc);
            }
            engine.encode(&mut enc, &q, controls, &brush.take(), t - elapsed);
            elapsed = t;
            engine.dispatch(&mut enc, &engine.audit, Some([19, 32, 1]));
            let bytes = engine.read(&d, &q, enc, W as u64 * 32 * 9 * 4);
            let rows: Vec<[f64; 9]> = bytemuck::cast_slice::<u8, f32>(&bytes)
                .as_chunks::<{ W * 9 }>()
                .0
                .iter()
                .map(|layer| {
                    let mut sum = [0.; 9];
                    for (i, v) in layer.iter().enumerate() {
                        assert!(v.is_finite() && *v >= 0.);
                        sum[i % 9] += *v as f64 * AREA as f64;
                    }
                    sum
                })
                .collect();
            for (z, row) in rows.iter().enumerate() {
                write!(
                    csv,
                    "{trial},{t},{},{:.4}",
                    z + 1,
                    (z as f32 + 0.5) * controls.stock[0] / LAYERS as f32
                )?;
                for value in row {
                    write!(csv, ",{value:.10}")?;
                }
                writeln!(csv)?;
            }
            let totals: [f64; 7] = std::array::from_fn(|k| {
                rows.iter()
                    .map(|r| if k == 0 { r[0] + r[1] + r[8] } else { r[k + 1] })
                    .sum()
            });
            let reference = initial.get_or_insert(totals);
            if trial == "edges" {
                *reference = [6., 1., 1., 1., 1., 1., 1.];
            }
            for (k, (&a, &b)) in totals.iter().zip(reference.iter()).enumerate() {
                assert!(
                    (a - b).abs() < 0.00002 * b.max(1.),
                    "{trial} t={t}, balance {k} changed from {b} to {a}"
                );
            }
            let back = rows[LAYERS - 1][2..8].iter().sum::<f64>();
            println!(
                "{trial} {t} ticks {:?}, liquid+lost {:.6}, colour {:.6}, back {back:.8}",
                start.elapsed(),
                totals[0],
                totals[1..].iter().sum::<f64>()
            );
            if t == 1 {
                assert_eq!(back, 0.);
            }
            if trial == "marker" && t == 1200 {
                assert!(back > 0.0001);
            }
            if trial == "edges" || !matches!(t, 120 | 480 | 1200) {
                continue;
            }
            for (name, mode) in [("desk", 0.), ("lens", 1.)] {
                if (mode == 0. && t != 120) || (mode == 1. && t == 480 && trial == "fountain") {
                    continue;
                }
                controls.camera[3] = if trial == "marker" && t == 1200 {
                    0.5
                } else {
                    0.
                };
                controls.horiz[3] = mode;
                controls.frame = frame_size(mode != 0., true);
                let [_, width, height, section] = controls.frame;
                controls.camera[2] = if mode == 0. { FIT_SPAN } else { 0.82 };
                let mut enc = d.create_command_encoder(&Default::default());
                engine.encode(&mut enc, &q, controls, &[], 0);
                engine.render(&mut enc);
                let rgba = engine.read(&d, &q, enc, u64::from(width * (height + section) * 4));
                let rgb: Vec<_> = rgba
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .flat_map(|p| p[..3].iter().copied())
                    .collect();
                crate::render::save_size(
                    &dir.join(format!("{trial}-{name}-{t}.png")),
                    &rgb,
                    width as usize,
                    (height + section) as usize,
                )?;
            }
        }
    }
    csv.flush()?;
    Ok(())
}
