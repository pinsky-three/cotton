use crate::microscope::{self as micro, Layer, Lens, View};
use crate::{
    model::*,
    paper::{HEIGHT, WIDTH},
    render::*,
    study::*,
};
use crate::{
    upload::{Upload, UploadPlugin},
    volume::{Orbit, PLANE},
};
use bevy::{
    prelude::{
        App, Camera2d, Commands, DefaultPlugins, PluginGroup, Res, ResMut, Resource, Startup, Time,
        Update, Window, WindowPlugin, default,
    },
    window::WindowResizeConstraints,
};
use bevy::{
    prelude::{Assets, Handle, Image as CanvasImage},
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use bevy_egui::EguiTextureHandle;
use bevy_egui::{EguiContexts, EguiPlugin, EguiPrimaryContextPass, egui::*};
use rayon::prelude::*;

const INK: Color32 = Color32::from_rgb(32, 32, 29);
const ACCENT: Color32 = Color32::from_rgb(221, 67, 19);
const MAT: Color32 = Color32::from_rgb(220, 218, 210);
const PANEL: Color32 = Color32::from_rgb(248, 247, 242);

#[derive(Resource)]
struct Lab {
    sheet: Sheet,
    plot: Plot,
    study: Study,
    pen: Pen,
    feed: f32,
    paused: bool,
    rate: f32,
    owed: f32,
    mode: Mode,
    view: View,
    lens: Lens,
    orbit: Orbit,
    cut: f32,
    tools: bool,
    last_paper: Option<(Mode, f32)>,
    fps: f32,
    layer: Layer,
    vectors: bool,
    pipette: bool,
    pl: f32,
    repeating: bool,
    origin: Option<usize>,
    last: Option<Point>,
    anchor: Option<Point>,
    overview: Option<(TextureHandle, u64)>,
    pixels: Vec<u8>,
    texture: Option<(Handle<CanvasImage>, TextureId)>,
    dirty: bool,
    message: String,
}
const FULL: View = View {
    center: CENTER,
    zoom: 1.,
};
impl Lab {
    fn microscopic(&self) -> bool {
        self.view.zoom >= micro::START
    }
    fn inspect(&mut self, p: Option<Point>) {
        self.focus(View {
            center: p.or(self.anchor).unwrap_or(self.view.center),
            ..micro::DEMO
        });
    }
    fn focus(&mut self, mut view: View) {
        for (k, dim) in SIZE.into_iter().enumerate() {
            let half = dim * 0.5 / view.zoom;
            view.center[k] = view.center[k].clamp(half, dim - half);
        }
        self.view = view;
        if self.microscopic() {
            self.lens.orient(
                self.sheet.network.as_ref().unwrap(),
                view,
                self.orbit,
                self.cut,
            );
        } else {
            self.repeating = false;
        }
        self.last = None;
        self.dirty = true;
        self.message.clear();
    }
    fn render(&mut self) {
        if self.microscopic() {
            self.lens.paint(&self.sheet, self.layer, &mut self.pixels);
        } else {
            render(&self.sheet, self.mode, &mut self.pixels);
        }
    }
    fn drop_at(&mut self, id: usize) {
        self.plot = Plot::default();
        self.sheet.microdrop(id, self.pen, self.pl);
        self.origin = Some(id);
        self.anchor = Some(self.sheet.network.as_ref().unwrap().nodes[id].pos);
        self.overview = None;
        self.dirty = true;
        self.message.clear();
    }
    fn replay(&mut self) {
        let net = self.sheet.network.as_ref().unwrap();
        let source = self
            .origin
            .filter(|&i| {
                self.view
                    .uv(net.nodes[i].pos)
                    .iter()
                    .all(|&v| (0.0..1.).contains(&v))
            })
            .or_else(|| self.lens.sample(net, self.view.center))
            .unwrap_or_else(|| net.nearest(self.view.center));
        self.sheet.clear();
        self.drop_at(source);
        self.paused = false;
        self.owed = 0.;
    }

    fn start(&mut self, study: Option<Study>) {
        self.origin = None;
        self.anchor = None;
        self.overview = None;
        self.repeating = false;
        if study.is_some() {
            self.focus(View {
                center: CENTER,
                zoom: 2.,
            });
        }
        self.sheet.clear();
        self.last = None;
        self.dirty = true;
        self.message.clear();
        self.owed = 0.;
        self.paused = false;
        self.plot = if let Some(s) = study {
            self.study = s;
            Plot::new(s, self.pen, self.feed)
        } else {
            Plot::default()
        };
    }
    fn tick(&mut self) {
        if self.repeating && self.sheet.ticks >= 300 {
            self.replay();
            return;
        }
        if self.plot.pending() || self.sheet.drying() || self.repeating {
            self.plot.step(&mut self.sheet);
            self.dirty = true;
        }
    }
    fn export(&mut self) -> std::result::Result<String, Box<dyn std::error::Error>> {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("exports");
        std::fs::create_dir_all(&dir)?;
        let time = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_millis();
        let name = format!("cotton-{time}.png");
        self.render();
        if self.microscopic() {
            save_size(&dir.join(&name), &self.pixels, micro::WIDTH, micro::HEIGHT)?;
        } else {
            save(&dir.join(&name), &self.pixels)?;
        }
        Ok(format!("Saved exports/{name}"))
    }
}

fn make_lab(microscope: bool) -> Lab {
    let mut lab = Lab {
        sheet: Sheet::with_network(137),
        plot: Plot::default(),
        study: Study::Interference,
        pen: PENS[0],
        feed: 2000. / 60.,
        paused: false,
        rate: 1.,
        owed: 0.,
        mode: Mode::Print,
        view: FULL,
        lens: Lens::default(),
        orbit: Orbit::OBLIQUE,
        cut: 0.08,
        tools: true,
        fps: 0.,
        last_paper: None,
        layer: Layer::Ink,
        vectors: microscope,
        pipette: microscope,
        pl: micro::DROP,
        repeating: false,
        origin: None,
        last: None,
        anchor: None,
        overview: None,
        pixels: vec![],
        texture: None,
        dirty: true,
        message: String::new(),
    };
    if microscope {
        lab.orbit = Orbit::default();
        lab.focus(micro::DEMO);
        lab.pen = PENS[1];
        lab.rate = 1.;
        lab.repeating = true;
        lab.replay();
    }
    lab
}

pub fn run(microscope: bool) {
    let lab = make_lab(microscope);
    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "Cotton   /   Pinsky Studio".into(),
                resolution: (1580, 1000).into(),
                resize_constraints: WindowResizeConstraints {
                    min_width: 920.,
                    min_height: 620.,
                    ..default()
                },
                ..default()
            }),
            ..default()
        }))
        .add_plugins(EguiPlugin::default())
        .add_plugins(UploadPlugin)
        .insert_resource(lab)
        .add_systems(
            Startup,
            |mut commands: Commands, mut window: bevy::prelude::Single<&mut Window>| {
                window.set_maximized(true);
                commands.spawn(Camera2d);
            },
        )
        .add_systems(Update, advance)
        .add_systems(EguiPrimaryContextPass, draw)
        .run();
}

fn advance(mut lab: ResMut<Lab>, time: Res<Time>) {
    if lab.paused || (!lab.plot.pending() && !lab.sheet.drying() && !lab.repeating) {
        return;
    }
    lab.owed = (lab.owed + time.delta_secs().min(0.1) * lab.rate).min(0.2);
    let start = std::time::Instant::now();
    while lab.owed >= DT {
        lab.owed -= DT;
        lab.tick();
        if start.elapsed().as_millis() > 16 {
            break;
        }
    }
}

fn draw(
    mut contexts: EguiContexts,
    mut state: ResMut<Lab>,
    mut images: ResMut<Assets<CanvasImage>>,
    mut upload: ResMut<Upload>,
    time: Res<Time>,
) -> bevy::prelude::Result {
    let lab = &mut *state;
    if time.delta_secs() > 0. {
        lab.fps = lab.fps * 0.92 + 0.08 / time.delta_secs();
    }
    let init = lab.texture.is_none();
    if init {
        let handle = images.add(CanvasImage::new_fill(
            Extent3d {
                width: WIDTH as u32,
                height: HEIGHT as u32,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            &[246, 243, 233, 255],
            TextureFormat::Rgba8UnormSrgb,
            default(),
        ));
        let id = contexts.add_image(EguiTextureHandle::Weak(handle.id()));
        lab.texture = Some((handle, id));
    }
    let ctx = contexts.ctx_mut()?;
    if init {
        let mut style = Style {
            visuals: Visuals::light(),
            ..default()
        };
        style.visuals.override_text_color = Some(INK);
        style.visuals.selection.bg_fill = Color32::from_rgb(255, 199, 163);
        style.visuals.selection.stroke.color = INK;
        style.visuals.widgets.inactive.bg_fill = Color32::from_rgb(234, 232, 226);
        style.visuals.widgets.inactive.weak_bg_fill = Color32::from_rgb(234, 232, 226);
        style.visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(252, 215, 186);
        style.visuals.widgets.active.bg_fill = ACCENT;
        style.spacing.item_spacing = vec2(8., 8.);
        style.spacing.button_padding = vec2(10., 6.);
        style.spacing.slider_width = 120.;
        style.spacing.interact_size.y = 24.;
        ctx.set_style(style);
    }
    if ctx.input(|i| i.key_pressed(Key::Space)) {
        lab.paused = !lab.paused;
    }
    if ctx.input(|i| i.key_pressed(Key::Tab)) {
        lab.tools = !lab.tools;
    }
    if lab.tools {
        TopBottomPanel::top("studio")
            .frame(
                Frame::new()
                    .fill(INK)
                    .inner_margin(Margin::symmetric(14, 7)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.colored_label(ACCENT, RichText::new("///").strong().size(20.));
                    ui.label(RichText::new("COTTON").size(19.).strong().color(PANEL));
                    ui.add_space(10.);
                    ui.label(
                        RichText::new(format!("36 × 24 mm   /   {:.0} fps", lab.fps))
                            .monospace()
                            .color(MAT),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .button(if lab.tools {
                                "Hide tools"
                            } else {
                                "Show tools"
                            })
                            .on_hover_text("Tab")
                            .clicked()
                        {
                            lab.tools = !lab.tools;
                        }
                        if ui.button("Export PNG").clicked() {
                            lab.message = lab.export().unwrap_or_else(|e| e.to_string());
                        }
                        if ui.button("Clear sheet").clicked() {
                            lab.start(None);
                        }
                        if ui
                            .button(if lab.paused { "Resume" } else { "Pause" })
                            .clicked()
                        {
                            lab.paused = !lab.paused;
                        }
                        ui.label(
                            RichText::new(format!("{:>6.2} s", lab.sheet.ticks as f32 * DT))
                                .monospace()
                                .color(PANEL),
                        );
                        let status = if lab.paused {
                            "PAUSED"
                        } else if lab.repeating {
                            "DROP LOOP"
                        } else if lab.plot.pending() {
                            "PLOTTING"
                        } else if lab.sheet.drying() {
                            "DRYING"
                        } else {
                            "DRY"
                        };
                        ui.colored_label(MAT, RichText::new(status).monospace());
                    });
                });
            });
    }
    if lab.tools {
        SidePanel::right("tools")
            .exact_width(288.)
            .resizable(false)
            .frame(Frame::new().fill(PANEL).inner_margin(18))
            .show(ctx, |ui| {
                ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| controls(ui, lab));
            });
    }
    CentralPanel::default()
        .frame(Frame::new().fill(MAT).inner_margin(6))
        .show(ctx, |ui| {
            if lab.tools {
                workbench(ui, lab, time.delta_secs());
            } else {
                let (area, response) = ui.allocate_exact_size(ui.available_size(), Sense::drag());
                canvas(ui, lab, area, response, time.delta_secs());
            }
        });
    if !lab.tools {
        Area::new(Id::new("return tools"))
            .fixed_pos(pos2(10., 10.))
            .order(Order::Foreground)
            .show(ctx, |ui| {
                if ui.button("Tools · Tab").clicked() {
                    lab.tools = true;
                }
            });
    }
    if lab.dirty {
        let updates = if lab.microscopic() {
            lab.render();
            lab.last_paper = None;
            let mut rgba = vec![255; micro::WIDTH * micro::HEIGHT * 4];
            rgba.par_chunks_mut(micro::WIDTH * 4)
                .zip(lab.pixels.par_chunks(micro::WIDTH * 3))
                .for_each(|(a, b)| {
                    for (out, rgb) in a
                        .as_chunks_mut::<4>()
                        .0
                        .iter_mut()
                        .zip(b.as_chunks::<3>().0)
                    {
                        out[..3].copy_from_slice(rgb);
                    }
                });
            vec![Patch {
                x: 0,
                y: 0,
                w: micro::WIDTH,
                h: micro::HEIGHT,
                rgba,
            }]
        } else {
            let key = Some((lab.mode, lab.sheet.stock.tooth));
            let full = lab.last_paper != key;
            lab.last_paper = key;
            patches(&lab.sheet, lab.mode, full)
        };
        if !updates.is_empty() {
            upload.image = lab.texture.as_ref().unwrap().0.id();
            upload.patches = std::sync::Arc::new(updates);
            upload.seq += 1;
        }
        lab.sheet.changes = Changes::default();
        lab.dirty = false;
    }
    Ok(())
}

fn section(ui: &mut Ui, title: &str) {
    ui.label(
        RichText::new(title)
            .monospace()
            .color(ACCENT)
            .strong()
            .size(13.),
    );
}
fn slider(
    ui: &mut Ui,
    label: &str,
    val: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    suffix: &str,
) -> bool {
    ui.horizontal(|ui| {
        ui.add_sized([66., 22.], Label::new(label));
        ui.spacing_mut().slider_width = 98.;
        ui.add(Slider::new(val, range).suffix(suffix).max_decimals(2))
            .changed()
    })
    .inner
}

fn navigator(ui: &mut Ui, lab: &mut Lab) {
    // Decimated projection of the same state. Refresh at most every
    // 12 simulated steps to keep the microscope responsive.
    const STRIDE: usize = 4;
    let tick = lab.sheet.ticks;
    if lab
        .overview
        .as_ref()
        .is_none_or(|(_, t)| tick.abs_diff(*t) >= 12 || (tick != *t && !lab.sheet.drying()))
    {
        let mut rgb = Vec::with_capacity(W * H * 3 / (STRIDE * STRIDE));
        for y in (0..H).step_by(STRIDE) {
            for x in (0..W).step_by(STRIDE) {
                rgb.extend(shade(lab.sheet.sample(y * W + x), Mode::Print).map(|c| c as u8));
            }
        }
        let image = ColorImage::from_rgb([W / STRIDE, H / STRIDE], &rgb);
        if let Some((handle, t)) = &mut lab.overview {
            handle.set(image, TextureOptions::LINEAR);
            *t = tick;
        } else {
            lab.overview = Some((
                ui.ctx()
                    .load_texture("sheet map", image, TextureOptions::LINEAR),
                tick,
            ));
        }
    }
    let (rect, response) = ui.allocate_exact_size(vec2(240., 160.), Sense::click_and_drag());
    if (response.clicked() || response.dragged())
        && let Some(p) = response.interact_pointer_pos()
    {
        let uv = (p - rect.min) / rect.size();
        lab.focus(View {
            center: [uv.x * SIZE[0], uv.y * SIZE[1]],
            ..lab.view
        });
    }
    let painter = ui.painter_at(rect);
    painter.image(
        lab.overview.as_ref().unwrap().0.id(),
        rect,
        Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
        Color32::WHITE,
    );
    let [x, y] = lab.view.center;
    let center = rect.min + rect.size() * vec2(x / SIZE[0], y / SIZE[1]);
    let field = Rect::from_center_size(center, rect.size() / lab.view.zoom);
    painter.rect_stroke(
        field.expand(1.),
        0.,
        Stroke::new(3_f32, Color32::WHITE),
        StrokeKind::Outside,
    );
    painter.rect_stroke(field, 0., Stroke::new(2_f32, ACCENT), StrokeKind::Outside);
    response.on_hover_text("Click or drag to follow another part of this stroke");
}

fn controls(ui: &mut Ui, lab: &mut Lab) {
    if lab.microscopic() {
        section(ui, "3D    FIBRE MICROSCOPE");
        navigator(ui, lab);
        let mut cut = lab.cut * 1000.;
        let moved = slider(ui, "Tilt", &mut lab.orbit.tilt, 0.0..=70.0, "°")
            | slider(ui, "Rotate", &mut lab.orbit.yaw, -180.0..=180.0, "°")
            | slider(ui, "Section", &mut cut, 5.0..=80.0, " µm");
        if moved {
            lab.cut = cut * 0.001;
            lab.focus(lab.view);
        }
        ui.weak("Lower section to see buried strands.");
        ui.separator();
        ui.horizontal(|ui| {
            if ui
                .selectable_value(&mut lab.pipette, false, "Draw")
                .clicked()
            {
                lab.repeating = false;
            }
            ui.selectable_value(&mut lab.pipette, true, "Microdrop");
            if ui
                .button("+8 ms")
                .on_hover_text("Pause and take one 1/120 second step")
                .clicked()
            {
                lab.paused = true;
                lab.tick();
            }
        });
        if lab.pipette {
            slider(ui, "Volume", &mut lab.pl, 1.0..=120.0, " pL");
            ui.horizontal(|ui| {
                if ui
                    .button("Replay drop")
                    .on_hover_text("Clear sheet and dose the last source again")
                    .clicked()
                {
                    lab.replay();
                }
                if ui.checkbox(&mut lab.repeating, "Loop 2.5 s").changed() && lab.repeating {
                    lab.replay();
                }
            });
            ui.label("Click a strand to dose it. Replay and Loop clear the sheet.");
        } else {
            ui.label("Shift + right-drag to orbit. Right-drag to pan. M fits the full sheet.");
        }
        ui.separator();
    }
    section(ui, "01    PEN & INK");
    ui.horizontal(|ui| {
        ui.spacing_mut().button_padding.x = 5.;
        ui.spacing_mut().item_spacing.x = 4.;
        for (label, pen) in [
            ("Hairline", HAIRLINE),
            ("Technical", PENS[0]),
            ("Fountain", PENS[1]),
            ("Marker", PENS[2]),
        ] {
            let selected = lab.pen.tip == pen.tip
                && (pen.tip != 0 || (lab.pen.diameter < 0.15) == (pen.diameter < 0.15));
            if ui.selectable_label(selected, label).clicked() {
                lab.pen = pen;
            }
        }
    });
    let inks = [
        ("Carbon", [32, 31, 32]),
        ("Indigo", [35, 59, 144]),
        ("Vermilion", [229, 72, 24]),
        ("Cyan", [86, 182, 230]),
        ("Ochre", [232, 183, 68]),
        ("Crimson", [226, 33, 74]),
    ];
    Grid::new("swatches")
        .num_columns(3)
        .spacing([5., 5.])
        .show(ui, |ui| {
            for (k, (label, [r, g, b])) in inks.into_iter().enumerate() {
                let swatch = Color32::from_rgb(r, g, b);
                let selected = k == lab.pen.ink;
                let caption = RichText::new(label).color(if k == 3 || k == 4 {
                    INK
                } else {
                    Color32::WHITE
                });
                let button = Button::new(caption)
                    .fill(swatch)
                    .stroke(Stroke::new(if selected { 2_f32 } else { 0_f32 }, INK));
                let r = ui.add_sized([76., 26.], button);
                if selected {
                    ui.painter().rect_stroke(
                        r.rect.shrink(2.),
                        2.,
                        Stroke::new(1_f32, Color32::WHITE),
                        StrokeKind::Inside,
                    );
                }
                if r.clicked() {
                    lab.pen.ink = k;
                }
                if k % 3 == 2 {
                    ui.end_row();
                }
            }
        });
    ui.weak(match lab.pen.ink {
        0 => "Pigment  /  water",
        1 => "Dye  /  water",
        _ => "Dye  /  alcohol",
    });
    ui.add_enabled_ui(!lab.microscopic() || !lab.pipette, |ui| {
        slider(ui, "Nib", &mut lab.pen.diameter, 0.08..=3., " mm");
        slider(ui, "Flow", &mut lab.pen.flow, 2.0..=1200., " nL/s");

        slider(ui, "Angle", &mut lab.pen.angle, -90.0..=90., "°");
    });
    slider(ui, "Load", &mut lab.pen.strength, 0.0..=2., "×");
    ui.separator();
    ui.horizontal(|ui| {
        ui.spacing_mut().button_padding.x = 5.;
        ui.spacing_mut().item_spacing.x = 5.;
        ui.label("Time");
        for rate in [0.05, 0.25, 1., 2., 4.] {
            ui.selectable_value(&mut lab.rate, rate, format!("{rate}×"));
        }
    });
    ui.separator();
    section(ui, "02    COTTON   /   300 g/m²");
    let dry = !lab.sheet.drying();
    let p = &mut lab.sheet.stock;
    ui.add_enabled_ui(dry, |ui| {
        slider(ui, "Caliper", &mut p.caliper, 350.0..=750., " µm");
    })
    .response
    .on_hover_text("Set thickness on a dry or clear sheet");
    slider(ui, "Sizing", &mut p.sizing, 0.0..=1., "");
    lab.dirty |= slider(ui, "Tooth", &mut p.tooth, 0.0..=1.5, "");
    let mut rh = p.humidity * 100.;
    if slider(ui, "Humidity", &mut rh, 10.0..=95., "%") {
        p.humidity = rh / 100.;
    }
    ui.monospace(format!(
        "{:.0}% void space  ·  30 µm grid",
        p.porosity() * 100.
    ));
    ui.separator();
    section(ui, "03    PLOT STUDIES");
    Grid::new("plots")
        .num_columns(2)
        .spacing([8., 6.])
        .show(ui, |ui| {
            for (i, (study, label)) in STUDIES.into_iter().enumerate() {
                if ui
                    .add_sized([114., 28.], Button::new(label).selected(lab.study == study))
                    .clicked()
                {
                    lab.start(Some(study));
                }
                if i % 2 == 1 {
                    ui.end_row();
                }
            }
        });
    ui.add_enabled_ui(matches!(lab.study, Study::Axioms | Study::Vertical), |ui| {
        slider(ui, "Feed", &mut lab.feed, 5.0..=80., " mm/s");
    });
    ui.label(match lab.study {
        Study::Contours => "Carbon contours cross three broad marker sweeps.",
        Study::Overprint => {
            "Grid Deformations palette. Cyan over ochre and crimson, with fine carbon contours."
        }
        Study::Turns => "Corner pauses of 0, 60 and 240 ms at 25 mm/s, left to right.",
        Study::Rewet => "After 5 s, compare untouched ink, a water pass and an alcohol pass.",
        Study::Interference => "Three preset inks cross while wet.",
        Study::Speed => "10, 25 and 50 mm/s from left to right. Each row uses a preset pen.",
        Study::Axioms => {
            "Axioms at actual scale. Select again to replot with the current pen and feed."
        }
        Study::Vertical => {
            "Pinsky Vertical curves. Select again to replot with the current pen and feed."
        }
    });
    ui.separator();
    ui.label(
        RichText::new("Experimental presets   /   Uncalibrated")
            .small()
            .weak(),
    );
}

fn canvas(ui: &mut Ui, lab: &mut Lab, area: Rect, response: Response, dt: f32) -> Option<Point> {
    let cursor = ui.input(|i| i.pointer.hover_pos());
    let size = vec2(SIZE[0], SIZE[1]) * (area.width() / SIZE[0]).min(area.height() / SIZE[1]);
    let sheet = Rect::from_center_size(area.center(), size);
    let pos = cursor.filter(|p| sheet.contains(*p));
    let point = |view: View, p: Pos2| {
        let uv = (p - sheet.min) / size;
        let [x, y] = view.min();
        [
            x + uv.x * SIZE[0] / view.zoom,
            y + uv.y * SIZE[1] / view.zoom,
        ]
    };
    let mut next = lab.view;
    let mut orbit = lab.orbit;
    let world = |view: View, p: Point| {
        if view.zoom >= micro::START {
            lab.orbit.unproject(view, p, PLANE)
        } else {
            p
        }
    };
    if let Some(p) = pos.filter(|_| response.hovered()) {
        let factor = ui.input(|i| (i.smooth_scroll_delta.y * 0.007).exp() * i.zoom_delta());
        next.zoom = (next.zoom * factor).clamp(1., micro::MAX);
        if next.zoom != lab.view.zoom {
            let before = world(lab.view, point(lab.view, p));
            let after = world(next, point(next, p));
            for k in 0..2 {
                next.center[k] += before[k] - after[k];
            }
        }
    }
    if response.dragged_by(PointerButton::Secondary) {
        let d = response.drag_delta();
        if lab.microscopic() && ui.input(|i| i.modifiers.shift) {
            orbit.yaw = (orbit.yaw + d.x * 0.35 + 180.).rem_euclid(360.) - 180.;
            orbit.tilt = (orbit.tilt - d.y * 0.3).clamp(0., 70.);
        } else {
            let current = world(next, point(next, sheet.center() - d));
            next.center = current;
        }
    }
    if lab.microscopic() && ui.input(|i| i.key_pressed(Key::T)) {
        orbit = if orbit == Orbit::default() {
            Orbit::OBLIQUE
        } else {
            Orbit::default()
        };
    }
    if next != lab.view || orbit != lab.orbit {
        lab.orbit = orbit;
        lab.focus(next);
    }
    if ui.input(|i| i.key_pressed(Key::M)) {
        if lab.microscopic() {
            lab.focus(FULL);
        } else {
            lab.inspect(pos.map(|p| point(lab.view, p)));
        }
    }
    let scale = size.x * lab.view.zoom / SIZE[0];
    let probe = pos.map(|p| point(lab.view, p));
    let nib = probe
        .map(|p| {
            if lab.microscopic() {
                lab.lens.point(p)
            } else {
                p
            }
        })
        .filter(|p| (0.0..SIZE[0]).contains(&p[0]) && (0.0..SIZE[1]).contains(&p[1]));
    let drop = lab.microscopic() && lab.pipette;
    let pressed =
        response.hovered() && ui.input(|i| i.pointer.button_pressed(PointerButton::Primary));
    if drop
        && pressed
        && let Some(pt) = probe
        && let Some(world) = nib
    {
        let net = lab.sheet.network.as_ref().unwrap();
        let i = lab
            .lens
            .sample(net, pt)
            .unwrap_or_else(|| net.nearest(world));
        lab.repeating = false;
        lab.drop_at(i);
    }
    if let Some(pt) = nib
        && !drop
        && (pressed || (lab.last.is_some() && response.dragged_by(PointerButton::Primary)))
        && !lab.paused
    {
        lab.repeating = false;
        lab.plot = Plot::default();
        lab.sheet.stroke(
            lab.pen,
            lab.last.unwrap_or(pt),
            pt,
            dt.clamp(0.001, 0.05) * lab.rate,
        );
        lab.message.clear();
        lab.dirty = true;
        if pressed {
            lab.overview = None;
        }
        lab.anchor = Some(pt);
        lab.last = Some(pt);
    } else {
        lab.last = None;
    }
    let painter = ui.painter_at(sheet);
    let uv = if lab.microscopic() {
        Rect::from_min_max(
            Pos2::ZERO,
            pos2(
                micro::WIDTH as f32 / WIDTH as f32,
                micro::HEIGHT as f32 / HEIGHT as f32,
            ),
        )
    } else {
        let [x, y] = lab.view.min();
        Rect::from_min_size(
            pos2(x / SIZE[0], y / SIZE[1]),
            Vec2::splat(1. / lab.view.zoom),
        )
    };
    painter.image(lab.texture.as_ref().unwrap().1, sheet, uv, Color32::WHITE);
    if lab.microscopic() {
        if lab.vectors {
            flow_arrows(&painter, sheet, lab);
        }
        if lab.sheet.network.as_ref().unwrap().tracers.enabled {
            particles(&painter, sheet, lab);
        }
    }
    let origin = sheet.left_bottom() + vec2(18., -16.);
    let bar = if scale > 4600. {
        0.01
    } else if scale > 2200. {
        0.025
    } else if scale > 900. {
        0.05
    } else if scale > 400. {
        0.1
    } else if scale > 180. {
        0.25
    } else {
        1.
    };
    let end = origin + vec2(scale * bar, 0.);
    painter.rect_filled(
        Rect::from_min_max(origin - vec2(6., 20.), end + vec2(6., 6.)),
        2.,
        PANEL.gamma_multiply(0.9),
    );
    painter.line_segment([origin, end], Stroke::new(2_f32, INK));
    painter.text(
        origin - vec2(0., 3.),
        Align2::LEFT_BOTTOM,
        if bar < 1. {
            format!("{:.0} µm", bar * 1000.)
        } else {
            "1 mm".into()
        },
        FontId::monospace(10.),
        INK,
    );
    if let Some(p) = pos {
        ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
        if drop {
            painter.circle_stroke(p, 6., Stroke::new(1_f32, ACCENT));
            return probe;
        }
        let (sin, cos) = lab.pen.angle.to_radians().sin_cos();
        let radius = lab.pen.diameter * scale * 0.5;
        let shape = (0..64)
            .map(|i| {
                let (mut y, mut x) = (i as f32 * std::f32::consts::TAU / 64.).sin_cos();
                if lab.pen.tip == 2 {
                    x = x.signum() * x.abs().sqrt();
                    y = y.signum() * y.abs().sqrt();
                }
                y *= [1., 0.74, 0.33][lab.pen.tip];
                let mut d = vec2(x * cos - y * sin, x * sin + y * cos);
                if lab.microscopic() {
                    let [u, v, _] = lab.orbit.axes();
                    let a = glam::vec3(d.x, d.y, 0.);
                    d = vec2(u.dot(a), v.dot(a));
                }
                p + radius * d
            })
            .collect();
        painter.add(Shape::closed_line(shape, Stroke::new(1_f32, ACCENT)));
    }
    probe
}

fn particles(painter: &Painter, rect: Rect, lab: &Lab) {
    let net = lab.sheet.network.as_ref().unwrap();
    let screen = |p| {
        let [x, y] = lab.view.uv(p);
        rect.min + vec2(x, y) * rect.size()
    };
    let [x, y, _] = lab.orbit.axes();
    let center = glam::Vec2::from_array(lab.view.center);
    let project = |i: u32| {
        let v = net.nodes[i as usize].xyz() - center.extend(PLANE);
        (center + glam::vec2(x.dot(v), y.dot(v))).to_array()
    };
    for p in &net.tracers.particles {
        let n = &net.nodes[p.at as usize];
        if n.z > lab.cut {
            continue;
        }
        let q = project(p.at);
        let Some(id) = lab.lens.sample(net, q) else {
            continue;
        };
        if net.nodes[id].strand != n.strand {
            continue;
        }
        let b = screen(q);
        if p.at != p.from {
            let a = screen(project(p.from));
            let color = if net.nodes[p.from as usize].strand != n.strand {
                Color32::GOLD
            } else {
                Color32::from_rgb(56, 236, 255)
            };
            painter.line_segment([a, b], Stroke::new(1.4_f32, color));
        }
        painter.circle_filled(b, 2.3, Color32::from_black_alpha(135));
        painter.circle_filled(b, 1.55, Color32::from_rgb(122, 246, 251));
    }
}

fn flow_arrows(painter: &Painter, sheet: Rect, lab: &Lab) {
    let net = lab.sheet.network.as_ref().unwrap();
    let screen = |p| {
        let [u, v] = lab.view.uv(p);
        sheet.min + vec2(u * sheet.width(), v * sheet.height())
    };
    for f in &net.transfers {
        let from = &net.nodes[f.from as usize];
        let to = &net.nodes[f.to as usize];
        if from.z > lab.cut || to.z > lab.cut {
            continue;
        }
        let a = lab.orbit.project(lab.view, from.xyz());
        let b = lab.orbit.project(lab.view, to.xyz());
        let mid = [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5];
        // Keep arrows off unrelated overlying strands.
        let Some(id) = lab.lens.sample(net, mid) else {
            continue;
        };
        if net.nodes[id].strand != net.nodes[f.from as usize].strand
            && net.nodes[id].strand != net.nodes[f.to as usize].strand
        {
            continue;
        }
        let vector = screen(b) - screen(a);
        if vector.length() < 4. {
            continue;
        }
        let span = vector.normalized() * (vector.length() * 0.68).min(38.);
        let start = screen(mid) - 0.5 * span;
        let tint = if f.bridge {
            Color32::from_rgb(255, 192, 57)
        } else {
            Color32::from_rgb(78, 240, 246)
        };
        let width = 0.9 + (f.pl / 0.015).min(1.).sqrt() * 1.3;
        painter.arrow(
            start,
            span,
            Stroke::new(width + 1.8, Color32::from_black_alpha(175)),
        );
        painter.arrow(start, span, Stroke::new(width, tint));
    }
}

fn workbench(ui: &mut Ui, lab: &mut Lab, dt: f32) {
    ui.horizontal_wrapped(|ui| {
        if lab.microscopic() {
            for (layer, label) in micro::LAYERS {
                if ui.selectable_value(&mut lab.layer, layer, label).changed() {
                    lab.dirty = true;
                    lab.message.clear();
                }
            }
            let net = lab.sheet.network.as_mut().unwrap();
            let mut tracking = net.tracers.enabled;
            if ui
                .checkbox(&mut tracking, "Particles")
                .on_hover_text("Trace sampled solvent on connected fibres. Try 0.05× time.")
                .changed()
            {
                net.track(tracking);
            }
            ui.checkbox(&mut lab.vectors, "Flow").on_hover_text(
                "Liquid moved during the last step. Cyan follows a fibre, gold crosses a contact.",
            );
        } else {
            for (m, name) in MODES {
                if ui.selectable_value(&mut lab.mode, m, name).changed() {
                    lab.dirty = true;
                    lab.message.clear();
                }
            }
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui.button("Fit").clicked() {
                lab.focus(FULL);
            }
            if lab.microscopic() {
                if ui
                    .button(if lab.orbit == Orbit::default() {
                        "Tilt 3D"
                    } else {
                        "Top view"
                    })
                    .on_hover_text("T · switch camera")
                    .clicked()
                {
                    lab.orbit = if lab.orbit == Orbit::default() {
                        Orbit::OBLIQUE
                    } else {
                        Orbit::default()
                    };
                    lab.focus(lab.view);
                }
            } else if ui
                .button("3D fibres · M")
                .on_hover_text("84× at the last mark · M zooms under the cursor")
                .clicked()
            {
                lab.orbit = Orbit::OBLIQUE;
                lab.inspect(None);
            }
            ui.monospace(format!("{:.1}×", lab.view.zoom));
        });
    });
    ui.add_space(2.);
    let size = vec2(ui.available_width(), (ui.available_height() - 54.).max(80.));
    let (area, response) = ui.allocate_exact_size(size, Sense::drag());
    let probe = canvas(ui, lab, area, response, dt);
    ui.add_space(6.);
    if lab.microscopic() {
        let net = lab.sheet.network.as_ref().unwrap();
        if let Some(i) = probe.and_then(|p| lab.lens.sample(net, p)) {
            let n = &net.nodes[i];
            let s = net.state[i];
            let when = s
                .arrival
                .map_or("dry".into(), |t| format!("{:.0} ms", t as f32 * DT * 1000.));
            let fixed = s.fixed.iter().sum::<f32>();
            ui.monospace(format!(
                "Fibre {}    Z {:.1} µm   Film {:.3} pL   Wall {:.3} pL   Fixed {fixed:.3} pL eq.   First wet {when}",
                n.strand,
                n.z*1000.,
                s.film.volume(),
                s.wall
            ));
        } else {
            ui.monospace(format!(
                "Field {:.0} × {:.0} µm    {} sites reached    Scroll to zoom · Right-drag to pan",
                lab.view.span()[0] * 1000.,
                lab.view.span()[1] * 1000.,
                net.arrivals
            ));
        }
        if !lab.message.is_empty() {
            ui.label(&lab.message);
        } else if net.tracers.enabled {
            ui.monospace(format!(
                "{} solvent tracers   ·   {} wet sites   ·   Gold marks a crossing",
                net.tracers.particles.len(),
                net.active_count()
            ));
        } else if lab.vectors && lab.layer == Layer::Ink {
            ui.monospace("Liquid flow    /    cyan along a fibre    ·    gold across a contact");
        } else {
            ui.monospace(match lab.layer{
                Layer::Ink=>"Shift + right-drag to orbit   ·   T for top view   ·   M to fit   ·   Space to pause",
                Layer::Arrival=>"First wetting    /    gold 0 ms    ·    blue ≥1500 ms    ·    grey unreached",
                Layer::Wall=>"Absorbed water    /    dark 0%    ·    cyan 25%    ·    white 100% of wall capacity",
                Layer::Liquid=>"Liquid film    /    dark 0%    ·    cyan 25%    ·    white ≥100% of nominal volume",
                Layer::Fixed=>"Fixed colour    /    dark 0%    ·    cyan 25%    ·    white ≥100% of nominal volume",
            });
        }
        return;
    }
    ui.horizontal_wrapped(|ui|{
            if let Some([x,y])=probe {
                let c=lab.sheet.sample(crate::network::index([x,y]));
                let fixed=c.fixed.iter().chain(&c.buried).sum::<f32>();
                ui.monospace(format!("{x:.2}, {y:.2} mm   Film {:.2}   Pores {:.2}   Fibres {:.2}   Core {:.2}   Fixed {fixed:.2} µm",
                    c.film.volume(),c.pores.volume(),c.bound,c.core.volume()));
            }else{
                ui.monospace("Drag to draw   ·   M for 3D fibres   ·   Scroll to zoom   ·   Right-drag to pan   ·   Tab for tools");
            }
        });
    if !lab.message.is_empty() {
        ui.label(&lab.message);
    } else if lab.mode != Mode::Print {
        ui.monospace("Equivalent depth    /    dark 0    ·    cyan 3    ·    white ≥12 µm");
    } else {
        let net = lab.sheet.network.as_ref().unwrap();
        let b = &lab.sheet.budget;
        let supplied = b.supplied.iter().sum::<f64>();
        let lost = b.evaporated.iter().sum::<f64>();
        ui.monospace(format!(
            "{:.2}M sites   ·   {} wet    /    In {supplied:.2} nL    On sheet {:.2} nL    Lost {lost:.2} nL", net.nodes.len() as f32/1e6, net.active_count(),
            (supplied - lost).max(0.)
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pointer_stroke_and_m_inspect_the_same_off_centre_mark() {
        let ctx = Context::default();
        let mut lab = make_lab(false);
        lab.texture = Some((Handle::default(), TextureId::Managed(0)));
        let frame = |lab: &mut Lab, events| {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(900., 600.))),
                events,
                ..default()
            };
            let _ = ctx.run(input, |ctx| {
                CentralPanel::default().frame(Frame::NONE).show(ctx, |ui| {
                    let (rect, response) = ui.allocate_exact_size(vec2(900., 600.), Sense::drag());
                    canvas(ui, lab, rect, response, 1. / 60.);
                });
            });
        };
        let a = pos2(190., 145.);
        let b = pos2(240., 165.);
        let button = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        let key = |pressed| Event::Key {
            key: Key::M,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        frame(&mut lab, vec![]);
        frame(&mut lab, vec![Event::PointerMoved(a), button(a, true)]);
        frame(&mut lab, vec![Event::PointerMoved(b)]);
        frame(&mut lab, vec![button(b, false)]);
        assert!(lab.sheet.budget.supplied[0] > 0.);
        lab.tick();
        let dose = lab.sheet.budget.supplied;
        let mid = pos2(215., 155.);
        frame(&mut lab, vec![Event::PointerMoved(mid), key(true)]);
        assert_eq!(lab.view.zoom, micro::DEMO.zoom);
        let p = lab.view.center;
        assert!((p[0] - 8.6).abs() < 0.001 && (p[1] - 6.2).abs() < 0.001);
        assert!(lab.sheet.sample(crate::network::index(p)).color(0) > 0.);
        let net = lab.sheet.network.as_ref().unwrap();
        assert!(
            net.bins[crate::network::index(p)]
                .iter()
                .any(|&j| net.state[j as usize].film.color[0] > 0.)
        );
        frame(&mut lab, vec![key(false)]);
        frame(&mut lab, vec![key(true)]);
        assert_eq!(lab.view, FULL);
        assert_eq!(lab.sheet.budget.supplied, dose);
        assert_eq!(lab.sheet.ticks, 1);
        assert!(!lab.repeating);
    }
}
