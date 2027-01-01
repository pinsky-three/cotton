//! Drawing and inspection on one GPU-resident sheet.
mod parameters;
use super::works::{CONTRACORRIENTE, Mapping, PIECES, Print, animation};
use super::{
    Brush, Controls, Dose, Engine, FIT_SPAN, HEIGHT, LAYERS, SECTION, SECTION_ASPECT, WIDTH, scan,
};
use crate::{
    model::*,
    study::{Plot, STUDIES, Study},
    volume::Orbit,
};
use bevy::{
    input::gestures::{PinchGesture, RotationGesture},
    prelude::{
        App, AssetId, Assets, Camera2d, Commands, DefaultPlugins, Handle, Image,
        IntoScheduleConfigs, Local, MessageReader, PluginGroup, Res, ResMut, Resource, Single,
        Startup, Time, Window, WindowPlugin, default,
    },
    render::{
        Render, RenderApp, RenderSystems,
        extract_resource::{ExtractResource, ExtractResourcePlugin},
        render_asset::RenderAssets,
        renderer::{RenderDevice, RenderQueue},
        texture::GpuImage,
    },
};
use bevy_egui::{EguiContexts, EguiPlugin, EguiPrimaryContextPass, EguiTextureHandle, egui::*};
use glam::Vec2 as V2;
use parameters::Editor;
use std::sync::{Arc, Mutex};

const BLACK: Color32 = Color32::from_rgb(32, 32, 29);
const RED: Color32 = Color32::from_rgb(208, 69, 25);
const CREAM: Color32 = Color32::from_rgb(247, 245, 238);
const BASE: Color32 = Color32::from_rgb(224, 221, 211);

#[derive(Clone, Default, Resource, ExtractResource)]
struct Packet {
    image: AssetId<Image>,
    serial: u64,
    artwork: Option<ArtView>,
    params: Controls,
    ticks: u32,
    clear: bool,
    export: bool,
    doses: Arc<Vec<Dose>>,
    result: Arc<Mutex<String>>,
}
fn render(
    packet: Res<Packet>,
    images: Res<RenderAssets<GpuImage>>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
    mut engine: Local<Option<Engine>>,
    mut last: Local<u64>,
    mut prints: Local<[Option<Print>; PIECES.len()]>,
) {
    if packet.serial == *last {
        return;
    }
    let Some(image) = images.get(packet.image) else {
        return;
    };
    let d = device.wgpu_device();
    if let Some(view) = packet.artwork {
        let piece = &PIECES[view.index].with_mapping(view.mapping);
        let height = HEIGHT + SECTION;
        let print = prints[view.index].get_or_insert_with(|| Print::new(d, piece, WIDTH, height));
        let mut enc = d.create_command_encoder(&default());
        print.update_geometry(d, piece);
        print.ivory = view.ivory;
        print.progress = animation::progress(view.seconds);
        print.draw(
            &queue,
            &mut enc,
            piece,
            [WIDTH, height],
            view.centre - view.extent * 0.5,
            view.extent / V2::new(WIDTH as f32, height as f32),
        );
        enc.copy_buffer_to_texture(
            wgpu::TexelCopyBufferInfo {
                buffer: &print.out,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(WIDTH * 4),
                    rows_per_image: None,
                },
            },
            image.texture.as_image_copy(),
            wgpu::Extent3d {
                width: WIDTH,
                height,
                depth_or_array_layers: 1,
            },
        );
        queue.submit([enc.finish()]);
        *last = packet.serial;
        return;
    }
    let gpu = engine.get_or_insert_with(|| Engine::new(d, &queue));
    let mut enc = d.create_command_encoder(&default());
    if packet.clear {
        gpu.clear(&mut enc);
    }
    gpu.encode(&mut enc, &queue, packet.params, &packet.doses, packet.ticks);
    let [_, width, height, section] = packet.params.frame;
    gpu.render(&mut enc);
    enc.copy_buffer_to_texture(
        wgpu::TexelCopyBufferInfo {
            buffer: &gpu.out,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(width * 4),
                rows_per_image: None,
            },
        },
        image.texture.as_image_copy(),
        wgpu::Extent3d {
            width,
            height: height + section,
            depth_or_array_layers: 1,
        },
    );
    if packet.export {
        let bytes = gpu.read(d, &queue, enc, (width * (height + section) * 4) as u64);
        let result = packet.result.clone();
        let aspect = packet.params.view[0];
        std::thread::spawn(move || {
            let mut rgb = Vec::new();
            // The two viewports are stretched independently by egui. Restore
            // their physical aspect ratios when exporting the raw GPU rows.
            export_rows(
                width as usize,
                &mut rgb,
                &bytes,
                (width as f32 / aspect).round().clamp(1., 4096.) as usize,
                height as usize,
            );
            if section > 0 {
                export_rows(
                    width as usize,
                    &mut rgb,
                    &bytes[(width * height * 4) as usize..],
                    (width as f32 / SECTION_ASPECT).round() as usize,
                    section as usize,
                );
            }
            let name = format!(
                "gpu-{}.png",
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_millis()
            );
            let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("exports");
            let save = || -> Result<(), Box<dyn std::error::Error>> {
                std::fs::create_dir_all(&dir)?;
                crate::render::save_size(
                    &dir.join(&name),
                    &rgb,
                    width as usize,
                    rgb.len() / (3 * width as usize),
                )
            };
            *result.lock().unwrap() =
                save().map_or_else(|e| e.to_string(), |()| format!("Saved exports/{name}"));
        });
    } else {
        queue.submit([enc.finish()]);
    }
    *last = packet.serial;
}

fn export_rows(width: usize, rgb: &mut Vec<u8>, rgba: &[u8], rows: usize, height: usize) {
    let pitch = width * 4;
    rgb.reserve(rows * width * 3);
    for y in 0..rows {
        let row =
            ((y as f32 + 0.5) * height as f32 / rows as f32 - 0.5).clamp(0., (height - 1) as f32);
        let a = row.floor() as usize * pitch;
        let b = (row.ceil() as usize) * pitch;
        let f = row.fract();
        for x in (0..pitch).step_by(4) {
            for c in x..x + 3 {
                rgb.push((rgba[a + c] as f32 * (1. - f) + rgba[b + c] as f32 * f).round() as u8);
            }
        }
    }
}

#[derive(Resource)]
struct Studio {
    texture: Option<(Handle<Image>, TextureId)>,
    camera: V2,
    span: f32,
    fitted: bool,
    orbit_tool: bool,
    aspect: f32,
    shade: f32,
    orbit: Orbit,
    section: bool,
    probe: V2,
    pinned: bool,
    depth: f32,
    channel: usize,
    azimuth: f32,
    elevation: f32,
    warmth: f32,
    brightness: f32,
    pen: Pen,
    stock: Stock,
    brush: Brush,
    plot: Plot,
    prev: Option<Point>,
    paused: bool,
    rate: f32,
    time: f32,
    ticks: u64,
    tools: bool,
    drop: bool,
    pl: f32,
    fps: f32,
    clear: bool,
    step: bool,
    export: bool,
    preview: bool,
    marked: bool,
    artwork: Option<ArtView>,
    editor: Editor,
}
impl Studio {
    fn new(micro: bool) -> Self {
        let mut s = Self {
            texture: None,
            camera: V2::from_array(CENTER),
            span: FIT_SPAN,
            fitted: true,
            orbit_tool: false,
            aspect: 2.,
            shade: 0.25,
            orbit: Orbit::default(),
            section: true,
            probe: V2::from_array(CENTER),
            pinned: false,
            depth: 0.,
            channel: 0,
            azimuth: -130.,
            elevation: 44.,
            warmth: 0.28,
            brightness: 1.,
            pen: PENS[1],
            stock: Stock::default(),
            brush: Brush::default(),
            plot: Plot::default(),
            prev: None,
            paused: false,
            rate: 1.,
            time: 0.,
            ticks: 0,
            tools: true,
            drop: micro,
            pl: 96.,
            fps: 0.,
            clear: false,
            step: false,
            export: false,
            preview: micro,
            marked: false,
            artwork: None,
            editor: Editor::default(),
        };
        if micro {
            s.inspect(s.camera);
            s.rate = 0.25;
        }
        s
    }
    fn inspect(&mut self, p: V2) {
        self.camera = p;
        self.span = 0.72;
        self.fitted = false;
        self.orbit = Orbit {
            tilt: 27.,
            yaw: -15.,
        };
        self.prev = None;
    }
    fn fit(&mut self) {
        self.camera = V2::from_array(CENTER);
        self.span = FIT_SPAN;
        self.fitted = true;
        self.orbit_tool = false;
        self.orbit = Orbit::default();
        self.depth = 0.;
        self.prev = None;
    }
    fn rotate(&mut self, yaw: f32, tilt: f32) {
        self.orbit.yaw = (self.orbit.yaw + yaw + 180.).rem_euclid(360.) - 180.;
        self.orbit.tilt = (self.orbit.tilt + tilt).clamp(-63., 63.);
        self.prev = None;
    }
    fn frame_sheet(&mut self) {
        if !self.fitted {
            return;
        }
        // Project the whole slab into the viewport. During orbit only
        // pull back when a corner would leave the fitted view.
        let [u, v, _] = self.orbit.axes();
        let size = V2::from_array(SIZE);
        let width = u.truncate().abs().dot(size);
        let height = v.truncate().abs().dot(size) + 2. * v.z.abs() * self.stock.caliper * 0.001;
        let required = height.max(width / self.aspect) * self.aspect.min(1.5);
        self.span = FIT_SPAN.max(required * FIT_SPAN / SIZE[0]);
    }
    fn reset(&mut self) {
        self.clear = true;
        self.ticks = 0;
        self.pinned = false;
        self.marked = false;
        self.time = 0.;
        self.plot = Plot::default();
        self.prev = None;
        self.brush.drops.clear();
        self.preview = false;
    }
    fn start_plot(&mut self, study: Study) {
        self.reset();
        self.fit();
        self.span = 25.;
        self.fitted = false;
        self.paused = false;
        self.pinned = false;
        self.plot = Plot::new(study, self.pen, 2000. / 60.);
    }
    fn scan_light(&mut self) {
        self.azimuth = -130.;
        self.elevation = 44.;
        self.warmth = 0.;
        self.brightness = 1.;
        self.shade = 0.;
    }
    fn scan_study(&mut self, plot: Plot, field_mm: f32) {
        self.reset();
        self.fit();
        self.scan_light();
        self.drop = false;
        self.channel = 0;
        self.fitted = false;
        self.probe = self.camera;
        self.pinned = true;
        self.span = field_mm * 1.5;
        self.rate = 1.;
        self.paused = false;
        self.pen = PENS[0];
        self.plot = plot;
    }
    fn junction(&mut self) {
        self.scan_study(scan::junction(), 8.);
        // Leave the probe on the crossing while bringing both bands into view.
        self.camera.x = scan::CROP_CENTRE[0];
    }
    fn frame_bands(&mut self) {
        self.fit();
        self.camera = V2::from_array(scan::CROP_CENTRE);
        let [w, h] = scan::CROP_SIZE;
        self.span = h.max(w / self.aspect) * self.aspect.min(1.5);
        self.fitted = false;
    }
    fn micro(&self) -> bool {
        self.span <= 1.8
    }
    fn controls(&self) -> Controls {
        let [u, v, _] = self.orbit.axes();
        let (sn, cs) = self.azimuth.to_radians().sin_cos();
        let (z, l) = self.elevation.to_radians().sin_cos();
        let p = self.stock;
        let clip = if self.micro() {
            if self.depth >= p.caliper * (1. - 0.5 / LAYERS as f32) {
                p.caliper * 0.001
            } else {
                self.depth.min(p.caliper * (1. - 1. / LAYERS as f32)) * 0.001
            }
        } else {
            0.
        };
        Controls {
            stock: [p.caliper, p.sizing, p.humidity, p.tooth],
            frame: super::frame_size(self.micro(), self.section),
            camera: [self.camera.x, self.camera.y, self.span, clip],
            horiz: [u.x, u.y, u.z, self.micro() as u8 as f32],
            vert: [v.x, v.y, v.z, self.channel as f32],
            probe: [
                self.probe.x,
                self.probe.y,
                p.caliper * 0.001 * SECTION_ASPECT,
                self.brightness,
            ],
            light: [cs * l, sn * l, z, self.warmth],
            view: [self.aspect, self.shade, 0., 0.],
            sheet_offset: [0.; 4],
        }
    }
    fn mm_per_point(&self, rect: Rect) -> f32 {
        self.span / rect.width().min(1.5 * rect.height())
    }
    fn world(&self, rect: Rect, p: Pos2) -> V2 {
        let offset = (p - rect.center()) * self.mm_per_point(rect);
        let [x, y, _] = self.orbit.axes();
        self.camera
            + x.truncate() * offset.x
            + y.truncate() * (offset.y / y.truncate().length_squared())
    }
    fn screen(&self, rect: Rect, p: V2) -> Pos2 {
        let v = (p - self.camera).extend(0.);
        let [x, y, _] = self.orbit.axes();
        rect.center() + vec2(v.dot(x), v.dot(y)) / self.mm_per_point(rect)
    }
    fn pulse(&mut self, p: V2) {
        let id = crate::network::index(p.to_array());
        self.brush
            .add(id as u32, self.pen, self.pl / PL_PER_UM, true);
        if !self.pinned {
            self.probe = p;
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
struct ArtView {
    index: usize,
    centre: V2,
    extent: V2,
    zoom: f32,
    mapping: Mapping,
    ivory: bool,
    patch: bool,
    seconds: f32,
    playing: bool,
}
impl ArtView {
    fn new(index: usize) -> Self {
        let extent = PIECES[index].extent();
        Self {
            index,
            centre: extent * 0.5,
            extent,
            zoom: 1.,
            mapping: Mapping::ORIGINAL,
            ivory: PIECES[index].generated(),
            patch: false,
            seconds: animation::DURATION,
            playing: false,
        }
    }

    fn fit(&mut self) {
        self.zoom = 1.;
        self.centre = PIECES[self.index].extent() * 0.5;
    }

    fn toggle_play(&mut self) {
        if self.seconds >= animation::DURATION {
            self.seconds = 0.;
        }
        self.playing = !self.playing;
    }

    fn advance(&mut self, dt: f32) {
        if self.playing {
            self.seconds = (self.seconds + dt).min(animation::DURATION);
            self.playing = self.seconds < animation::DURATION;
        }
    }
}
fn gallery(ctx: &Context, s: &mut Studio, frame: &mut Packet, pad: Trackpad, dt: f32) {
    let mut view = s.artwork.unwrap();
    view.advance(dt);
    let mut back = false;
    let mut replay = false;
    let mut scale = 1.;
    TopBottomPanel::top("art_header")
        .frame(
            Frame::new()
                .fill(BLACK)
                .inner_margin(Margin::symmetric(16, 10)),
        )
        .show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(RED, RichText::new("///").size(20.).strong());
                ui.label(
                    RichText::new("COTTON    /    DRY PRINTS")
                        .monospace()
                        .color(CREAM)
                        .size(16.),
                );
                for (i, label) in ["01   Bands", "02   Contours", "03   Conformal"]
                    .iter()
                    .enumerate()
                {
                    let text =
                        RichText::new(*label).color(if i == view.index { BLACK } else { CREAM });
                    if ui.selectable_label(i == view.index, text).clicked() {
                        view = ArtView::new(i);
                    }
                }
                if PIECES[view.index].generated() {
                    s.editor.toolbar(ui);
                }
                ui.add_space(12.);
                if ui.button("−").clicked() {
                    scale = 0.67;
                }
                if ui.button("+").clicked() {
                    scale = 1.5;
                }
                if ui.button("Fit").clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                    view.fit();
                }
                ui.label(
                    RichText::new(format!("{:.1}×", view.zoom))
                        .monospace()
                        .color(CREAM),
                );
                if ui.button("Studio").clicked() {
                    back = true;
                }
            });
        });
    TopBottomPanel::bottom("art_footer")
        .frame(
            Frame::new()
                .fill(CREAM)
                .inner_margin(Margin::symmetric(16, 9)),
        )
        .show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                if ui
                    .checkbox(&mut view.patch, "Select 36 × 24 mm patch")
                    .changed()
                {
                    view.playing = false;
                    view.seconds = animation::DURATION;
                }
                if view.patch {
                    if ui.button("Clear sheet & replay patch").clicked() {
                        replay = true;
                    }
                    ui.label(if PIECES[view.index].generated() {
                        "Wet study · carbon on natural cotton"
                    } else {
                        "Approximate colours · six ink channels"
                    });
                } else {
                    ui.separator();
                    let label = if view.playing {
                        "Pause"
                    } else if view.seconds >= animation::DURATION {
                        "Animate"
                    } else {
                        "Play"
                    };
                    if ui.button(label).on_hover_text("Space").clicked() {
                        view.toggle_play();
                    }
                    ui.spacing_mut().slider_width = 190.;
                    let scrub = ui.add(
                        Slider::new(&mut view.seconds, 0.0..=animation::DURATION)
                            .show_value(false)
                            .smart_aim(false),
                    );
                    if scrub.changed() || scrub.dragged() {
                        view.playing = false;
                    }
                    if !ctx.wants_keyboard_input() && ui.input(|i| i.key_pressed(Key::Space)) {
                        view.toggle_play();
                    }
                    ui.monospace(format!(
                        "{:04.1} / {:.0} s",
                        view.seconds,
                        animation::DURATION
                    ));
                    if ui.button("Finish").clicked() {
                        view.seconds = animation::DURATION;
                        view.playing = false;
                    }
                    ui.separator();
                    ui.label("Drag to pan   ·   Scroll or pinch to zoom   ·   Double-click to fit");
                }
            });
        });
    if PIECES[view.index].generated() {
        s.editor.panel(ctx);
        view.mapping = s.editor.mapping();
        view.ivory = s.editor.ivory();
    }
    let piece = &PIECES[view.index].with_mapping(view.mapping);
    CentralPanel::default().frame(Frame::NONE).show(ctx, |ui| {
        let (rect, response) = ui.allocate_exact_size(ui.available_size(), Sense::drag());
        let size = V2::new(rect.width(), rect.height());
        let fit = (piece.extent() / size).max_element() * 1.045;
        let before = fit / view.zoom;
        let mut anchor = V2::ZERO;
        if let Some(p) = response.hover_pos() {
            let d = p - rect.center();
            anchor = V2::new(d.x, d.y);
            scale *= (ui.input(|i| i.smooth_scroll_delta.y) * 0.006 + pad.pinch).exp()
                * ui.input(|i| i.zoom_delta());
        }
        view.zoom = (view.zoom * scale).clamp(1., 100.);
        let step = fit / view.zoom;
        let drag = response.drag_delta();
        view.centre += anchor * (before - step) - V2::new(drag.x, drag.y) * step;
        view.centre = view.centre.clamp(V2::ZERO, piece.extent());
        if response.double_clicked() {
            view.fit();
        }
        view.extent = size * (fit / view.zoom);
        let painter = ui.painter_at(rect);
        painter.image(
            s.texture.as_ref().unwrap().1,
            rect,
            Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
            Color32::WHITE,
        );
        if view.patch {
            let mm = piece.mm() * fit / view.zoom;
            painter.rect_stroke(
                Rect::from_center_size(rect.center(), vec2(SIZE[0] / mm, SIZE[1] / mm)),
                0.,
                Stroke::new(1.5_f32, RED),
                StrokeKind::Outside,
            );
        }
        response.on_hover_cursor(CursorIcon::Grab);
    });
    if back || replay {
        if replay {
            s.scan_study(piece.replay(view.centre), 24.);
            s.section = true;
            s.pinned = false;
            s.rate = 2.;
        }
        s.artwork = None;
        return;
    }
    s.artwork = Some(view);
    if frame.artwork != Some(view) {
        frame.artwork = Some(view);
        frame.serial += 1;
    }
}
pub enum Start {
    Contracorriente,
    Conformal,
    Art,
    Desk,
    Microscope,
    ScanStudy,
}

pub fn run(start: Start) {
    let mut studio = Studio::new(matches!(start, Start::Microscope));
    if matches!(start, Start::ScanStudy) {
        studio.junction();
    }
    if matches!(start, Start::Art) {
        studio.artwork = Some(ArtView::new(0));
    }
    if matches!(start, Start::Contracorriente | Start::Conformal) {
        studio.artwork = Some(ArtView::new(CONTRACORRIENTE));
        if matches!(start, Start::Conformal) {
            studio.editor.select(super::works::Family::Sine);
        }
    }
    let mut app = App::new();
    app.add_plugins(DefaultPlugins.set(WindowPlugin {
        primary_window: Some(Window {
            title: "Cotton   /   GPU Studio".into(),
            resolution: (1440, 960).into(),
            ..default()
        }),
        ..default()
    }))
    .add_plugins(EguiPlugin::default())
    .add_plugins(ExtractResourcePlugin::<Packet>::default())
    .init_resource::<Packet>()
    .insert_resource(studio)
    .add_systems(
        Startup,
        |mut cmd: Commands, mut win: Single<&mut Window>| {
            win.set_maximized(true);
            cmd.spawn(Camera2d);
        },
    )
    .add_systems(EguiPrimaryContextPass, ui);
    app.sub_app_mut(RenderApp)
        .add_systems(Render, render.in_set(RenderSystems::PrepareResources));
    app.run();
}

fn ui(
    mut contexts: EguiContexts,
    mut images: ResMut<Assets<Image>>,
    mut studio: ResMut<Studio>,
    mut frame: ResMut<Packet>,
    time: Res<Time>,
    mut pinches: MessageReader<PinchGesture>,
    mut twists: MessageReader<RotationGesture>,
) -> bevy::prelude::Result {
    let s = &mut *studio;
    let init = s.texture.is_none();
    // Winit supplies native Mac trackpad events separately from egui.
    let pad = Trackpad {
        pinch: pinches.read().map(|g| g.0).sum(),
        twist: twists.read().map(|g| g.0).sum(),
    };
    if init {
        let img = Image::new_fill(
            wgpu::Extent3d {
                width: WIDTH,
                height: HEIGHT + SECTION,
                depth_or_array_layers: 1,
            },
            wgpu::TextureDimension::D2,
            &[220, 216, 204, 255],
            wgpu::TextureFormat::Rgba8UnormSrgb,
            default(),
        );
        let h = images.add(img);
        let id = contexts.add_image(EguiTextureHandle::Weak(h.id()));
        frame.image = h.id();
        s.texture = Some((h, id));
    }
    let ctx = contexts.ctx_mut()?;
    if init {
        let mut style = Style {
            visuals: Visuals::light(),
            ..default()
        };
        style.visuals.override_text_color = Some(BLACK);
        style.visuals.selection.bg_fill = Color32::from_rgb(251, 196, 154);
        style.visuals.selection.stroke.color = BLACK;
        style.visuals.widgets.inactive.weak_bg_fill = Color32::from_rgb(232, 228, 218);
        style.visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(245, 210, 184);
        style.visuals.widgets.active.bg_fill = RED;
        style.spacing.item_spacing = vec2(6., 6.);
        style.spacing.button_padding = vec2(8., 5.);
        style.spacing.slider_width = 100.;
        ctx.set_style(style);
    }
    if s.artwork.is_some() {
        gallery(ctx, s, &mut frame, pad, time.delta_secs());
        return Ok(());
    }
    let dt = time.delta_secs().min(0.08);
    if dt > 0. {
        s.fps += 0.08 * (1. / dt - s.fps);
    }
    ctx.input(|i| {
        if i.key_pressed(Key::Tab) {
            s.tools = !s.tools;
        }
        if i.key_pressed(Key::Space) {
            s.paused = !s.paused;
        }
        if i.key_pressed(Key::C) {
            s.section = !s.section;
        }
        if i.key_pressed(Key::O) {
            s.orbit_tool = !s.orbit_tool;
            s.prev = None;
        }
        if i.key_pressed(Key::T) {
            s.orbit = if s.orbit == Orbit::default() {
                Orbit {
                    tilt: 37.,
                    yaw: -12.,
                }
            } else {
                Orbit::default()
            };
        }
        if i.key_pressed(Key::Escape) {
            s.fit();
        }
    });
    if s.tools {
        TopBottomPanel::top("status")
            .frame(
                Frame::new()
                    .fill(BLACK)
                    .inner_margin(Margin::symmetric(15, 9)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.colored_label(RED, RichText::new("///").size(20.).strong());
                    ui.label(RichText::new("COTTON").strong().color(CREAM).size(18.));
                    ui.add_space(8.);
                    ui.label(
                        RichText::new("GPU    /    32 LAYERS")
                            .color(BASE)
                            .monospace(),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button("Hide tools").on_hover_text("Tab").clicked() {
                            s.tools = false;
                        }
                        if ui.button("Export PNG").clicked() {
                            s.export = true;
                            *frame.result.lock().unwrap() = "Saving…".into();
                        }
                        if ui.button("Clear").clicked() {
                            s.reset();
                        }
                        if ui
                            .button(if s.paused { "Resume" } else { "Pause" })
                            .on_hover_text("Space")
                            .clicked()
                        {
                            s.paused = !s.paused;
                        }
                        if ui.button("+8 ms").clicked() {
                            s.paused = true;
                            s.step = true;
                        }
                        ui.label(
                            RichText::new(format!(
                                "{:.2} s   {:.0} fps  ",
                                s.ticks as f32 * DT,
                                s.fps
                            ))
                            .color(CREAM)
                            .monospace(),
                        );
                    });
                });
            });
        SidePanel::right("parameters")
            .exact_width(272.)
            .resizable(false)
            .frame(Frame::new().fill(CREAM).inner_margin(14))
            .show(ctx, |ui| {
                ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| panel(ui, s));
            });
    }
    CentralPanel::default()
        .frame(Frame::new().fill(BASE).inner_margin(6))
        .show(ctx, |ui| workspace(ui, s, &frame, dt, pad));
    if !s.tools {
        Area::new(Id::new("open"))
            .fixed_pos(pos2(8., 8.))
            .order(Order::Foreground)
            .show(ctx, |ui| {
                if ui.button("Tools · Tab").clicked() {
                    s.tools = true;
                }
            });
    }
    if s.preview && !init {
        s.preview = false;
        s.pulse(s.probe);
    }
    let mut ticks = 0;
    if s.step {
        ticks = 1;
        s.step = false;
    }
    s.marked |= !s.brush.drops.is_empty() || s.plot.pending();
    if !s.paused && s.marked {
        s.time = (s.time + dt * s.rate).min(0.2);
        while s.time >= DT && ticks < 12 {
            s.time -= DT;
            s.plot.advance(|pen, a, b, dt| {
                s.brush.stroke(pen, a, b, dt);
                if !s.pinned {
                    s.probe = V2::from_array(b);
                }
            });
            ticks += 1;
        }
    }
    s.ticks += ticks as u64;
    let params = s.controls();
    if init
        || frame.artwork.take().is_some()
        || s.export
        || s.clear
        || ticks > 0
        || !s.brush.drops.is_empty()
        || bytemuck::bytes_of(&frame.params) != bytemuck::bytes_of(&params)
    {
        frame.serial += 1;
        frame.params = params;
        frame.doses = Arc::new(s.brush.take());
        frame.ticks = ticks;
        frame.clear = std::mem::take(&mut s.clear);
        frame.export = std::mem::take(&mut s.export);
    }
    Ok(())
}
#[derive(Default, Clone, Copy)]
struct Trackpad {
    pinch: f32,
    twist: f32,
}
fn workspace(ui: &mut Ui, s: &mut Studio, frame: &Packet, dt: f32, pad: Trackpad) {
    if s.tools {
        ui.horizontal_wrapped(|ui| {
            if ui.selectable_label(!s.micro(), "Desk").clicked() {
                s.fit();
            }
            if ui.selectable_label(s.micro(), "Fibres · M").clicked() {
                s.inspect(s.probe);
            }
            ui.toggle_value(&mut s.section, "Section · C");
            ui.toggle_value(&mut s.orbit_tool,"Orbit · O")
                .on_hover_text("Drag or swipe to orbit. Hold Option or use the middle button for temporary orbit.");
            if ui.button("Top · T").clicked() {
                s.orbit = Orbit::default();
            }
            if ui.button("Fit").clicked() {
                s.fit();
            }
            if ui
                .button("Marker soak")
                .on_hover_text("Clear the sheet and watch a high-load marker deposit")
                .clicked()
            {
                s.reset();
                s.fit();
                s.section = true;
                s.pinned = true;
                s.probe = s.camera;
                s.drop = false;
                s.pen = PENS[2];
                s.rate = 1.;
                s.paused = false;
                s.channel = 0;
                s.brush.stroke(s.pen, CENTER, CENTER, 0.6);
            }
            if ui
                .button("Scan study")
                .on_hover_text("Clear and draw the peach and olive junction under neutral light")
                .clicked()
            {
                s.junction();
            }
            if ui.button("Art proofs").on_hover_text("Inspect the full-size dry prints").clicked(){
                s.artwork=Some(ArtView::new(0));
                s.prev=None;
            }
            ui.menu_button("Plot study", |ui| {
                if ui.button("Frame both bands").on_hover_text("Fit the scan crop without restarting the plot").clicked() {
                    s.frame_bands();
                    ui.close();
                }
                if ui
                    .button("Peach return")
                    .on_hover_text("Clear and draw the open curve from the scans")
                    .clicked()
                {
                    s.scan_study(scan::peach_return(),14.9);
                    ui.close();
                }
                if ui
                    .button("Scan swatches")
                    .on_hover_text("Clear and compare the four reference strokes")
                    .clicked()
                {
                    s.scan_study(scan::swatches(),12.);
                    ui.close();
                }
                for (study, name) in STUDIES {
                    if ui
                        .button(name)
                        .on_hover_text("Clear and plot this study")
                        .clicked()
                    {
                        s.start_plot(study);
                        ui.close();
                    }
                }
            });
            ui.monospace(format!("{:.1}×", FIT_SPAN / s.span));
        });
    }
    let footer = if s.tools { 24. } else { 0. };
    let slice = if s.section {
        (ui.available_width() / SECTION_ASPECT).min(ui.available_height() * 0.16) + 23.
    } else {
        0.
    };
    let size = vec2(
        ui.available_width(),
        (ui.available_height() - slice - footer).max(80.),
    );
    let (area, response) = ui.allocate_exact_size(size, Sense::drag());
    canvas(ui, s, area, response, dt, pad);
    if s.section {
        section(ui, s, slice - 23.);
    }
    if s.tools {
        let result = frame.result.lock().unwrap();
        if !result.is_empty() {
            ui.small(result.as_str());
        } else {
            ui.monospace(if s.orbit_tool {
                "Drag or swipe to orbit    ·    Pinch to zoom    ·    O to draw    ·    Esc to fit"
            } else {
                "Drag to draw    ·    Scroll or pinch to zoom    ·    Right-drag to pan    ·    Option-drag to orbit"
            });
        }
    }
}

fn title(ui: &mut Ui, t: &str) {
    ui.label(RichText::new(t).monospace().strong().color(RED));
}
fn slider(
    ui: &mut Ui,
    name: &str,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    unit: &str,
) {
    ui.horizontal(|ui| {
        ui.add_sized([60., 21.], Label::new(name));
        ui.add(Slider::new(value, range).suffix(unit).max_decimals(2));
    });
}
fn panel(ui: &mut Ui, s: &mut Studio) {
    title(ui, "01    PEN & INK");
    ui.horizontal(|ui| {
        ui.spacing_mut().button_padding.x = 4.;
        for (label, pen) in [
            ("Hairline", HAIRLINE),
            ("Technical", PENS[0]),
            ("Fountain", PENS[1]),
            ("Marker", PENS[2]),
        ] {
            let selected = s.pen.tip == pen.tip
                && (pen.tip != 0 || (s.pen.diameter < 0.15) == (pen.diameter < 0.15));
            if ui.selectable_label(selected, label).clicked() {
                s.orbit_tool = false;
                s.pen = pen;
                s.drop = false;
            }
        }
    });
    let inks = [
        ("Carbon", [31, 30, 29]),
        ("Indigo", [34, 54, 127]),
        ("Vermilion", [206, 67, 20]),
        ("Cyan", [86, 182, 230]),
        ("Ochre", [232, 183, 68]),
        ("Crimson", [221, 33, 74]),
        ("Olive", [136, 152, 48]),
        ("Peach", [243, 150, 101]),
        ("Orange", [236, 77, 37]),
    ];
    Grid::new("swatches").num_columns(3).show(ui, |ui| {
        for (k, (name, [r, g, b])) in inks.into_iter().enumerate() {
            let text = RichText::new(name).color(if k == 3 || k == 4 || k >= N {
                BLACK
            } else {
                Color32::WHITE
            });
            let button = Button::new(text).fill(Color32::from_rgb(r, g, b));
            let resp = ui.add_sized([75., 25.], button);
            let resp = if k >= N {
                resp.on_hover_text("Scan reference · load marker, angle and colour mix")
            } else {
                resp
            };
            if resp.clicked() {
                s.orbit_tool = false;
                if k >= N {
                    s.pen = scan::marker(k);
                    s.drop = false;
                } else {
                    if s.pen.ink >= N {
                        s.pen.strength = 1.;
                    }
                    s.pen.ink = k;
                }
            }
            if k == s.pen.ink {
                ui.painter().rect_stroke(
                    resp.rect.expand(1.),
                    3.,
                    Stroke::new(1.6_f32, BLACK),
                    StrokeKind::Outside,
                );
            }
            if k % 3 == 2 {
                ui.end_row();
            }
        }
    });
    ui.horizontal(|ui| {
        for (drop, label) in [(false, "Draw"), (true, "Drop")] {
            if ui
                .selectable_label(!s.orbit_tool && s.drop == drop, label)
                .clicked()
            {
                s.drop = drop;
                s.orbit_tool = false;
            }
        }
        if ui.button("Dose centre").clicked() {
            s.pulse(s.camera);
        }
    });
    if s.drop {
        slider(ui, "Drop", &mut s.pl, 1.0..=2000.0, " pL");
    } else {
        slider(ui, "Nib", &mut s.pen.diameter, 0.08..=3., " mm");
        slider(ui, "Flow", &mut s.pen.flow, 2.0..=1200., " nL/s");
        if s.pen.tip != 0 {
            slider(ui, "Angle", &mut s.pen.angle, -90.0..=90., "°");
        }
    }
    slider(ui, "Load", &mut s.pen.strength, 0.0..=2., "×");
    ui.horizontal(|ui| {
        ui.label("Time");
        for r in [0.05, 0.25, 1., 2., 4.] {
            ui.selectable_value(&mut s.rate, r, format!("{r}×"));
        }
    });
    ui.separator();
    title(ui, "02    THROUGH THE SHEET");
    ui.horizontal(|ui| {
        for (i, label) in ["Ink", "Liquid", "Wall", "Fixed"].into_iter().enumerate() {
            ui.selectable_value(&mut s.channel, i, label);
        }
    });
    ui.checkbox(&mut s.pinned, "Pin section to this point");
    ui.monospace(format!("X {:.2}   Y {:.2} mm", s.probe.x, s.probe.y));
    if s.micro() {
        slider(ui, "Depth", &mut s.depth, 0.0..=s.stock.caliper, " µm");
        ui.horizontal(|ui| {
            if ui.button("Front").clicked() {
                s.depth = 0.;
            }
            if ui.button("Back face").clicked() {
                s.depth = s.stock.caliper;
            }
            ui.small("Ink enters at 0 µm");
        });
    } else {
        ui.small("M opens the fibre view at the cursor. Click the section to inspect a depth.");
    }
    ui.separator();
    ui.horizontal(|ui| {
        title(ui, "03    LIGHT & CAMERA");
        if ui
            .button("Scan light")
            .on_hover_text("Neutral light without window shade")
            .clicked()
        {
            s.scan_light();
        }
    });
    ui.horizontal(|ui| {
        for (name, a, h, w, b, shade) in [
            ("Daylight", -130., 44., 0.28, 1., 0.25),
            ("Raking", -75., 17., 0.08, 1.05, 0.),
            ("Golden", 157., 34., 1., 1., 1.),
        ] {
            if ui.button(name).clicked() {
                s.azimuth = a;
                s.elevation = h;
                s.warmth = w;
                s.brightness = b;
                s.shade = shade;
            }
        }
    });
    slider(ui, "Light", &mut s.azimuth, -180.0..=180., "°");
    slider(ui, "Height", &mut s.elevation, 10.0..=88., "°");
    slider(ui, "Exposure", &mut s.brightness, 0.55..=1.35, "×");
    slider(ui, "Warmth", &mut s.warmth, 0.0..=1., "");
    slider(ui, "Window", &mut s.shade, 0.0..=1., "");
    slider(ui, "Tilt", &mut s.orbit.tilt, -63.0..=63., "°");
    slider(ui, "Rotate", &mut s.orbit.yaw, -180.0..=180., "°");
    ui.separator();
    title(ui, "04    COTTON   /   300 g/m²");
    ui.add_enabled_ui(!s.marked, |ui| {
        slider(ui, "Caliper", &mut s.stock.caliper, 350.0..=750., " µm")
    })
    .response
    .on_hover_text("Clear the sheet to change thickness");
    slider(ui, "Sizing", &mut s.stock.sizing, 0.0..=1., "");
    slider(ui, "Tooth", &mut s.stock.tooth, 0.0..=1.5, "");
    slider(ui, "Humidity", &mut s.stock.humidity, 0.1..=0.95, "");
    ui.separator();
    title(ui, "05    PLOT STUDIES");
    Grid::new("study").num_columns(2).show(ui, |ui| {
        for (i, (study, label)) in STUDIES.into_iter().enumerate() {
            if ui
                .add_sized([112., 25.], Button::new(label))
                .on_hover_text("Clear and plot this study")
                .clicked()
            {
                s.start_plot(study);
            }
            if i % 2 == 1 {
                ui.end_row();
            }
        }
    });
    ui.weak("Experimental model · uncalibrated");
}
fn canvas(ui: &mut Ui, s: &mut Studio, rect: Rect, resp: Response, dt: f32, pad: Trackpad) {
    s.aspect = rect.aspect_ratio().max(0.01);
    let mouse = ui
        .input(|i| i.pointer.hover_pos())
        .filter(|p| rect.contains(*p));
    let orbit_mode = s.orbit_tool || ui.input(|i| i.modifiers.alt);
    let right = resp.dragged_by(PointerButton::Secondary);
    let rotating = resp.dragged_by(PointerButton::Middle)
        || (right && ui.input(|i| i.modifiers.shift))
        || (orbit_mode && resp.dragged_by(PointerButton::Primary));
    if rotating {
        let d = resp.drag_delta();
        s.rotate(d.x * 0.35, -d.y * 0.32);
    } else if right {
        s.camera = s.world(rect, rect.center() - resp.drag_delta());
        s.fitted = false;
        s.prev = None;
    }
    let mut navigating = rotating || right || orbit_mode;
    if let Some(p) = mouse.filter(|_| resp.hovered()) {
        let (scroll, zoom, rotation, multi) = ui.input(|i| {
            (
                i.smooth_scroll_delta,
                i.zoom_delta(),
                i.rotation_delta(),
                i.multi_touch(),
            )
        });
        let swipe = if orbit_mode { scroll } else { Vec2::ZERO }
            + multi.map_or(Vec2::ZERO, |t| t.translation_delta);
        // RotationGesture is counterclockwise in degrees. egui measures
        // clockwise radians. Orbit the whole desk around the camera focus.
        let yaw = pad.twist - rotation.to_degrees() + swipe.x * 0.32;
        let tilt = -swipe.y * 0.28;
        if yaw != 0. || tilt != 0. {
            s.rotate(yaw, tilt);
            navigating = true;
        }
        s.frame_sheet();
        let wheel = if orbit_mode { 0. } else { scroll.y * 0.006 };
        let factor = (wheel + pad.pinch).exp() * zoom;
        if factor != 1. {
            let before = s.world(rect, p);
            s.span = (s.span / factor).clamp(FIT_SPAN / 360., 80.);
            s.camera += before - s.world(rect, p);
            s.fitted = false;
            navigating = true;
        }
        navigating |= multi.is_some();
    } else {
        s.frame_sheet();
    }
    s.camera = s.camera.clamp(V2::ZERO, V2::from_array(SIZE));
    let cursor = mouse
        .map(|m| s.world(rect, m))
        .filter(|p| p.min_element() >= 0. && p.x < SIZE[0] && p.y < SIZE[1]);
    if ui.input(|i| i.key_pressed(Key::M)) {
        if s.micro() {
            s.fit();
        } else {
            let p = cursor.unwrap_or(s.probe);
            if !s.pinned {
                s.probe = p;
            }
            s.inspect(p);
        }
    }
    let press =
        resp.contains_pointer() && ui.input(|i| i.pointer.button_pressed(PointerButton::Primary));
    if !navigating
        && let Some(p) = cursor
        && (press || (s.prev.is_some() && resp.dragged_by(PointerButton::Primary)))
    {
        s.plot = Plot::default();
        s.preview = false;
        if !s.pinned {
            s.probe = p;
        }
        if s.drop {
            if press {
                s.pulse(p);
            }
        } else if !s.paused {
            s.brush.stroke(
                s.pen,
                s.prev.unwrap_or(p.to_array()),
                p.to_array(),
                dt.clamp(0.001, 0.05) * s.rate,
            );
            s.prev = Some(p.to_array());
        }
    } else {
        s.prev = None;
    }
    let painter = ui.painter_at(rect);
    let [_, width, height, _] = super::frame_size(s.micro(), true);
    let scale = width as f32 / WIDTH as f32;
    let split = height as f32 / (HEIGHT + SECTION) as f32;
    painter.image(
        s.texture.as_ref().unwrap().1,
        rect,
        Rect::from_min_max(Pos2::ZERO, pos2(scale, split)),
        Color32::WHITE,
    );
    if s.section && resp.hovered() && (s.pinned || s.ticks > 0) {
        let d = V2::new(s.stock.caliper * 0.0005 * SECTION_ASPECT, 0.);
        let a = s.screen(rect, s.probe - d);
        let b = s.screen(rect, s.probe + d);
        let n = (b - a).normalized().rot90() * 4.;
        for pt in [a, b] {
            painter.line_segment([pt - n, pt + n], Stroke::new(1.6_f32, RED));
        }
    }
    if rotating || right {
        ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
    } else if orbit_mode && resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::Grab);
    } else if let Some(p) = mouse
        && resp.contains_pointer()
        && cursor.is_some()
    {
        ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
        if s.drop {
            painter.circle_stroke(p, 5., Stroke::new(1.5_f32, RED));
        } else {
            let radius = s.pen.diameter * 0.5;
            let (sn, cs) = s.pen.angle.to_radians().sin_cos();
            let points = (0..64)
                .map(|i| {
                    let (mut y, mut x) = (std::f32::consts::TAU * i as f32 / 64.).sin_cos();
                    if s.pen.tip == 2 {
                        x = x.signum() * x.abs().sqrt();
                        y = y.signum() * y.abs().sqrt();
                    }
                    y *= [1., 0.74, 0.33][s.pen.tip];
                    p + (s.screen(
                        rect,
                        s.camera + radius * V2::new(cs * x - sn * y, sn * x + cs * y),
                    ) - rect.center())
                })
                .collect();
            painter.add(Shape::closed_line(points, Stroke::new(1_f32, RED)));
        }
    }
    let w = s.span / s.mm_per_point(rect);
    let bar = [0.01, 0.025, 0.05, 0.1, 0.25, 0.5, 1., 2., 5.]
        .into_iter()
        .find(|x| *x / s.span >= 0.047)
        .unwrap_or(5.);
    let a = rect.left_bottom() + vec2(13., -12.);
    let b = a + vec2(bar * w / s.span, 0.);
    painter.rect_filled(
        Rect::from_min_max(a - vec2(6., 20.), b + vec2(6., 6.)),
        2.,
        CREAM,
    );
    painter.line_segment([a, b], Stroke::new(1.7_f32, BLACK));
    painter.text(
        a - vec2(0., 3.),
        Align2::LEFT_BOTTOM,
        if bar < 1. {
            format!("{:.0} µm", bar * 1000.)
        } else {
            format!("{bar} mm")
        },
        FontId::monospace(10.),
        BLACK,
    );
}

fn section(ui: &mut Ui, s: &mut Studio, h: f32) {
    let (area, response) = ui.allocate_exact_size(
        vec2(ui.available_width(), h.max(32.) + 18.),
        Sense::click_and_drag(),
    );
    let top = area.top() + 18.;
    let w = (area.width() - 60.)
        .min((area.height() - 18.) * SECTION_ASPECT)
        .max(1.);
    let r = Rect::from_min_size(
        pos2(area.center().x - w / 2., top),
        vec2(w, w / SECTION_ASPECT),
    );
    let p = ui.painter();
    let f = FontId::monospace(11.);
    p.text(
        r.left_top() - vec2(0., 3.),
        Align2::LEFT_BOTTOM,
        "LIVE SECTION   /   X–Z",
        f.clone(),
        BLACK,
    );
    p.text(
        r.right_top() - vec2(0., 3.),
        Align2::RIGHT_BOTTOM,
        format!(
            "{:.2} mm wide   ·   {:.0} µm deep",
            s.stock.caliper * 0.001 * SECTION_ASPECT,
            s.stock.caliper
        ),
        f.clone(),
        BLACK,
    );
    let [_, width, height, _] = super::frame_size(s.micro(), true);
    let scale = width as f32 / WIDTH as f32;
    let split = height as f32 / (HEIGHT + SECTION) as f32;
    p.image(
        s.texture.as_ref().unwrap().1,
        r,
        Rect::from_min_max(pos2(0., split), pos2(scale, scale)),
        Color32::WHITE,
    );
    for i in 0..=4 {
        let y = top + r.height() * i as f32 / 4.;
        p.line_segment(
            [pos2(r.left() - 6., y), pos2(r.left(), y)],
            Stroke::new(1_f32, BLACK),
        );
        p.text(
            pos2(r.left() - 9., y),
            Align2::RIGHT_CENTER,
            format!("{:.0}", s.stock.caliper * i as f32 / 4.),
            f.clone(),
            BLACK,
        );
    }
    if s.micro() {
        let line = top + r.height() * s.depth / s.stock.caliper;
        p.line_segment(
            [pos2(r.left(), line), pos2(r.right(), line)],
            Stroke::new(1_f32, RED),
        );
    }
    if let Some(pos) = ui
        .input(|i| i.pointer.hover_pos())
        .filter(|pt| r.contains(*pt))
    {
        let offset = (pos - r.min) / r.size();
        let d = s.stock.caliper * offset.y;
        let layer = (offset.y * LAYERS as f32).floor().min(31.) as usize + 1;
        p.line_segment(
            [pos2(pos.x, r.top()), pos2(pos.x, r.bottom())],
            Stroke::new(1_f32, RED),
        );
        let text = format!("L{layer:02}    {d:.0} µm");
        p.rect_filled(
            Rect::from_min_size(r.left_top(), vec2(116., 21.)),
            1.,
            BLACK,
        );
        p.text(
            r.left_top() + vec2(6., 4.),
            Align2::LEFT_TOP,
            text,
            f,
            CREAM,
        );
        if response.clicked() || response.dragged() {
            let point = s.probe
                + V2::new(
                    (offset.x - 0.5) * s.stock.caliper * 0.001 * SECTION_ASPECT,
                    0.,
                );
            if !s.micro() {
                s.inspect(point);
            } else {
                s.camera = point;
            }
            s.depth = d;
            s.pinned = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn playing_a_print_survives_fit_and_pauses_on_the_finished_sheet() {
        let mut view = ArtView::new(0);
        view.toggle_play();
        view.advance(4.);
        view.zoom = 4.;
        view.fit();
        assert_eq!(view.seconds, 4.);
        view.toggle_play();
        view.advance(10.);
        assert_eq!(view.seconds, 4.);
        view.toggle_play();
        view.advance(40.);
        assert!(!view.playing);
        assert_eq!(view.seconds, animation::DURATION);
    }

    #[test]
    fn crop_fits_without_moving_the_probe_or_clearing_the_plot() {
        let mut s = Studio::new(false);
        s.junction();
        let probe = s.probe;
        for aspect in [0.85, 1.5, 2.2] {
            s.aspect = aspect;
            s.frame_bands();
            let rect = Rect::from_min_size(Pos2::ZERO, vec2(1000. * aspect, 1000.));
            let half = V2::from_array(scan::CROP_SIZE) * 0.5;
            for corner in [s.camera - half, s.camera + half] {
                assert!(rect.expand(0.001).contains(s.screen(rect, corner)));
            }
            assert_eq!(s.probe, probe);
            assert!(s.plot.pending());
        }
    }
    #[test]
    fn render_targets_keep_aligned_rows_and_workgroups() {
        let mut s = Studio::new(false);
        for span in [0.8, 12.] {
            s.span = span;
            for section in [true, false] {
                s.section = section;
                let [_, w, h, cut] = s.controls().frame;
                assert_eq!(w * 4 % wgpu::COPY_BYTES_PER_ROW_ALIGNMENT, 0);
                assert_eq!((w | h | cut) % 8, 0);
                assert_eq!(w, 2 * h);
                assert_eq!(cut > 0, section);
                assert!(w <= WIDTH && h + cut <= HEIGHT + SECTION);
                if section {
                    assert_eq!(cut * WIDTH, SECTION * w);
                }
            }
        }
    }
    #[test]
    fn projection_round_trip_on_both_sides() {
        let mut s = Studio::new(false);
        for span in [45., 0.72, 0.125] {
            s.span = span;
            for tilt in [0., 27., 63.] {
                s.orbit = Orbit { tilt, yaw: 123. };
                for depth in [0., 180., 500.] {
                    s.depth = depth;
                    let r = Rect::from_min_size(pos2(8., 32.), vec2(1060., 442.));
                    let p = pos2(737., 234.);
                    assert!(s.screen(r, s.world(r, p)).distance(p) < 0.02);
                    if span < 1. && depth == 500. {
                        assert_eq!(s.controls().camera[3], 0.5);
                    }
                }
            }
        }
    }
    fn canvas_frame(
        ctx: &Context,
        s: &mut Studio,
        events: Vec<Event>,
        modifiers: Modifiers,
        pad: Trackpad,
    ) -> Rect {
        let raw = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200., 780.))),
            events,
            modifiers,
            ..default()
        };
        let mut area = Rect::NOTHING;
        let _ = ctx.run(raw, |ctx| {
            CentralPanel::default().show(ctx, |ui| {
                let (rect, resp) = ui.allocate_exact_size(ui.available_size(), Sense::drag());
                area = rect;
                canvas(ui, s, rect, resp, DT, pad);
            });
        });
        area
    }
    #[test]
    fn fit_stays_aligned_and_contains_rotated_corners() {
        let mut s = Studio::new(false);
        assert_eq!(s.orbit, Orbit::default());
        for aspect in [0.75, 1.5, 2.1] {
            s.aspect = aspect;
            let rect = Rect::from_min_size(Pos2::ZERO, vec2(600. * aspect, 600.));
            for yaw in [-165., -45., 0., 90., 125.] {
                for tilt in [-63., 0., 29., 63.] {
                    s.orbit = Orbit { yaw, tilt };
                    s.frame_sheet();
                    for x in [0., SIZE[0]] {
                        for y in [0., SIZE[1]] {
                            assert!(rect.shrink(1.).contains(s.screen(rect, V2::new(x, y))));
                        }
                    }
                }
            }
        }
        s.fit();
        assert_eq!(s.orbit, Orbit::default());
        assert_eq!(s.camera, V2::from_array(CENTER));
        assert!((SIZE[0] / s.span) > 0.95);
    }

    #[test]
    fn orbit_drags_over_desk_and_paper_do_not_ink() {
        for (primary_orbit, modifiers, button) in [
            (true, Modifiers::NONE, PointerButton::Primary),
            (false, Modifiers::ALT, PointerButton::Primary),
            (false, Modifiers::NONE, PointerButton::Middle),
            (false, Modifiers::SHIFT, PointerButton::Secondary),
        ] {
            let ctx = Context::default();
            let mut s = Studio::new(false);
            s.texture = Some((Handle::default(), TextureId::User(1)));
            s.orbit_tool = primary_orbit;
            let input = |s: &mut Studio, event| {
                canvas_frame(&ctx, s, vec![event], modifiers, Trackpad::default())
            };
            for start in [pos2(18., 390.), pos2(600., 390.)] {
                let finish = start + vec2(80., 64.);
                let before = s.orbit;
                input(&mut s, Event::PointerMoved(start));
                input(
                    &mut s,
                    Event::PointerButton {
                        pos: start,
                        button,
                        pressed: true,
                        modifiers,
                    },
                );
                input(&mut s, Event::PointerMoved(finish));
                input(
                    &mut s,
                    Event::PointerButton {
                        pos: finish,
                        button,
                        pressed: false,
                        modifiers,
                    },
                );
                assert_ne!(before.yaw, s.orbit.yaw);
                assert_ne!(before.tilt, s.orbit.tilt);
                assert!(s.brush.drops.is_empty());
                assert_eq!(s.camera, V2::from_array(CENTER));
            }
        }
    }

    #[test]
    fn trackpad_twists_the_scene_and_pinches_at_the_pointer() {
        let ctx = Context::default();
        let mut s = Studio::new(false);
        s.texture = Some((Handle::default(), TextureId::User(1)));
        let p = pos2(758., 371.);
        let input = |s: &mut Studio, pad| {
            canvas_frame(&ctx, s, vec![Event::PointerMoved(p)], Modifiers::NONE, pad)
        };
        input(&mut s, Trackpad::default());
        let rect = input(
            &mut s,
            Trackpad {
                pinch: 0.,
                twist: 21.,
            },
        );
        assert_eq!(s.orbit.yaw, 21.);
        let pos = s.world(rect, p);
        let span = s.span;
        input(
            &mut s,
            Trackpad {
                pinch: 0.25,
                twist: 0.,
            },
        );
        assert!(span > s.span);
        assert!(pos.distance(s.world(rect, p)) < 0.00001);
        assert!(s.brush.drops.is_empty());
    }
    #[test]
    fn drag_deposits_and_m_keeps_the_stroke() {
        let ctx = Context::default();
        let mut s = Studio::new(false);
        s.texture = Some((Handle::default(), TextureId::User(1)));
        let input = |events: Vec<Event>, s: &mut Studio| {
            canvas_frame(&ctx, s, events, Modifiers::NONE, Trackpad::default());
        };
        let a = pos2(600., 390.);
        let b = a + vec2(50., 0.);
        let button = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        input(vec![Event::PointerMoved(a)], &mut s);
        input(vec![button(a, true)], &mut s);
        input(vec![Event::PointerMoved(b)], &mut s);
        input(vec![button(b, false)], &mut s);
        let p = s.probe;
        assert!(p.x > 19.);
        let n = s.brush.drops.len();
        assert!(n > 300);
        input(
            vec![Event::Key {
                key: Key::M,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }],
            &mut s,
        );
        assert!(s.micro() && s.camera.distance(p) < 0.0001);
        assert_eq!(s.brush.drops.len(), n);
    }
    #[test]
    fn calibrated_dose_and_moving_chisel_budget() {
        let mut s = Studio::new(false);
        s.pulse(s.probe);
        let dose = s.brush.take().pop().unwrap();
        assert_eq!(dose.id[1], 1);
        assert!((dose.ink[0] * PL_PER_UM - s.pl).abs() < 1e-4);
        assert_eq!(dose.ink[0], dose.ink[3]);
        s.brush.stroke(PENS[2], [16., 11.], [20., 13.], 0.125);
        let total: f64 = s
            .brush
            .take()
            .iter()
            .map(|d| d.ink[1] as f64 * AREA as f64)
            .sum();
        assert!((total - 85.).abs() < 0.001);
    }
}
