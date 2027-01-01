//! Live chart controls. A gesture is one edit, even when it renders many frames.
use super::{BASE, BLACK, CONTRACORRIENTE, CREAM, Mapping, PIECES, RED};
use crate::gpu::works::{Family, save_drawing};
use bevy_egui::egui::*;
use std::{
    fs,
    ops::RangeInclusive,
    path::{Path, PathBuf},
    thread::{self, JoinHandle},
};

#[derive(Clone, Copy, Debug, PartialEq)]
struct Drawing {
    map: Mapping,
    ivory: bool,
}

const ORIGINAL: Drawing = Drawing {
    map: Mapping::ORIGINAL,
    ivory: true,
};

struct Control<'a> {
    label: &'static str,
    value: &'a mut f32,
    range: RangeInclusive<f32>,
    precision: usize,
}

fn control<'a>(
    label: &'static str,
    value: &'a mut f32,
    range: RangeInclusive<f32>,
    precision: usize,
) -> Control<'a> {
    Control {
        label,
        value,
        range,
        precision,
    }
}

impl Family {
    fn method(self) -> &'static str {
        match self {
            Self::Reciprocal => "Reciprocal",
            Self::Exponential => "Exponential",
            Self::Sine => "Sine",
            Self::Mobius => "Möbius",
            Self::Logarithm => "Logarithm",
            Self::Polynomial => "Polynomial",
        }
    }
    fn labels(self) -> [&'static str; 6] {
        match self {
            Self::Reciprocal => [
                "Real part of c",
                "Imaginary part of c",
                "Surface twist (rad)",
                "Inner opening",
                "Outer opening",
                "Outer angle (rad)",
            ],
            Self::Exponential => [
                "Bend X",
                "Bend Y",
                "Spiral pitch",
                "Band width",
                "Seam offset",
                "Winding angle (rad)",
            ],
            Self::Sine => [
                "Wave shift X",
                "Wave shift Y",
                "Lane tilt",
                "Wave strength",
                "Second wave",
                "Wave phase (rad)",
            ],
            Self::Mobius => [
                "Bend X",
                "Bend Y",
                "Bank shift",
                "Disc spacing",
                "Hub size",
                "Spoke angle (rad)",
            ],
            Self::Logarithm => [
                "Log shift X",
                "Log shift Y",
                "Loop stretch",
                "Linear term",
                "Island width",
                "Hatch angle (rad)",
            ],
            Self::Polynomial => [
                "Bias X",
                "Bias Y",
                "Petal twist (rad)",
                "Fifth harmonic",
                "Petal width",
                "Lobe phase (rad)",
            ],
        }
    }
}

impl Mapping {
    pub(in crate::gpu) fn from_sliders(values: [f32; 8]) -> Option<Self> {
        let mut drawing = ORIGINAL;
        for (c, value) in drawing.controls().into_iter().zip(values) {
            if !c.range.contains(&value) {
                return None;
            }
            *c.value = value;
        }
        Some(drawing.map)
    }
}

impl Drawing {
    // The same limits apply to dragging, numeric entry and reopened drawings.
    fn controls(&mut self) -> [Control<'_>; 8] {
        let p = &mut self.map;
        [
            control("Real", &mut p.real, -1.0..=1.0, 3),
            control("Imaginary", &mut p.imaginary, -1.0..=1.0, 3),
            control(
                "Surface twist",
                &mut p.twist,
                -std::f32::consts::FRAC_PI_2..=std::f32::consts::FRAC_PI_2,
                3,
            ),
            control("Inner opening", &mut p.inner, 0.0..=0.95, 3),
            control("Outer opening", &mut p.outer, 0.0..=0.065, 4),
            control("Outer angle", &mut p.phase, 0.0..=std::f32::consts::TAU, 3),
            control("Rotation", &mut p.rotation, 0.0..=std::f32::consts::TAU, 3),
            control("Scale", &mut p.scale, 0.65..=2.8, 3),
        ]
    }

    // Walk the controls at different rates. Keep the scale and openings near
    // the middle of their range so the panel grid survives most variations.
    fn vary(&mut self, n: u32) {
        let rates = [
            0.618034, 0.414214, 0.732051, 0.236068, 0.645751, 0.316625, 0.605551, 0.123106,
        ];
        let widths = [0.70, 0.69, 0.86, 0.85, 0.76, 1., 1., 0.53];
        for ((c, rate), width) in self.controls().into_iter().zip(rates).zip(widths) {
            let t = 0.5 + width * ((n as f32 * rate).fract() - 0.5);
            let v = lerp(c.range, t);
            *c.value = emath::round_to_decimals(v as f64, c.precision) as f32;
        }
    }

    fn settings(mut self) -> String {
        let mut s = format!(
            "Paper = {}\n",
            if self.ivory { "indigo" } else { "natural" }
        );
        for c in self.controls() {
            s.push_str(&format!("{} = {}\n", c.label, c.value));
        }
        s.push_str(&format!(
            "Map = {}\nLayers = {}\nUnderlay = {}\n",
            self.map.family.slug(),
            self.map.layers,
            self.map.underlay.map_or("none", Family::slug)
        ));
        s
    }

    fn parse(text: &str) -> Option<Self> {
        let mut lines = text.lines();
        let mut drawing = ORIGINAL;
        drawing.ivory = match lines.next()? {
            "Paper = indigo" => true,
            "Paper = natural" => false,
            _ => return None,
        };
        for c in drawing.controls() {
            let (label, value) = lines.next()?.split_once(" = ")?;
            let number = value.parse::<f32>().ok()?;
            if label != c.label || !c.range.contains(&number) {
                return None;
            }
            *c.value = number;
        }
        // The original eight-slider saves ended after Scale.
        if let Some(header) = lines.next() {
            let lookup = |slug: &str| Family::ALL.into_iter().find(|f| f.slug() == slug);
            drawing.map.family = lookup(header.strip_prefix("Map = ")?)?;
            let layers = lines.next()?.strip_prefix("Layers = ")?.parse().ok()?;
            if !(1..=15).contains(&layers) {
                return None;
            }
            drawing.map.layers = layers;
            drawing.map.underlay = match lines.next()?.strip_prefix("Underlay = ")? {
                "none" => None,
                slug => Some(lookup(slug)?),
            };
        }
        Some(drawing)
    }
}

fn folder() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("exports/contracorriente")
}
fn saved(root: &Path) -> Vec<(u64, Drawing)> {
    let mut files: Vec<_> = fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|item| {
            let name = item.file_name().into_string().ok()?;
            let id = name.parse::<u64>().ok()?;
            let settings = fs::read_to_string(item.path().join("settings.txt")).ok()?;
            Some((id, Drawing::parse(&settings)?))
        })
        .collect();
    files.sort_unstable_by_key(|(id, _)| std::cmp::Reverse(*id));
    files
}
fn save(root: &Path, drawing: Drawing) -> Result<String, Box<dyn std::error::Error>> {
    fs::create_dir_all(root)?;
    let mut id = saved(root)
        .first()
        .map_or(1, |(id, _)| id.saturating_add(1));
    let dir = loop {
        let path = root.join(format!("{id:04}"));
        match fs::create_dir(&path) {
            Ok(()) => break path,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                id = id.checked_add(1).ok_or(e)?
            }
            Err(e) => return Err(e.into()),
        }
    };
    let piece = PIECES[CONTRACORRIENTE].with_mapping(drawing.map);
    save_drawing(&piece, &dir, drawing.ivory)?;
    fs::write(dir.join("settings.txt"), drawing.settings())?;
    Ok(format!("{id:04}"))
}

pub(super) struct Editor {
    open: bool,
    drawing: Drawing,
    undo: Vec<Drawing>,
    redo: Vec<Drawing>,
    dragging: bool,
    variation: u32,
    saving: Option<JoinHandle<Result<String, String>>>,
    message: String,
}

impl Default for Editor {
    fn default() -> Self {
        Self {
            open: true,
            drawing: ORIGINAL,
            undo: vec![],
            redo: vec![],
            dragging: false,
            variation: 0,
            saving: None,
            message: String::new(),
        }
    }
}

impl Editor {
    pub(super) fn select(&mut self, family: Family) {
        self.edit(
            Drawing {
                map: family.preset(),
                ivory: self.drawing.ivory,
            },
            false,
        );
    }

    pub(super) fn mapping(&self) -> Mapping {
        self.drawing.map
    }
    pub(super) fn ivory(&self) -> bool {
        self.drawing.ivory
    }

    fn edit(&mut self, next: Drawing, dragging: bool) {
        if self.drawing != next {
            if !self.dragging {
                self.undo.push(self.drawing);
            }
            self.redo.clear();
            self.drawing = next;
            self.dragging = dragging;
        }
        if !dragging {
            self.dragging = false;
        }
    }

    pub(super) fn toolbar(&mut self, ui: &mut Ui) {
        if ui
            .button(if self.drawing.ivory {
                "Use carbon"
            } else {
                "Use ivory"
            })
            .clicked()
        {
            self.edit(
                Drawing {
                    ivory: !self.drawing.ivory,
                    ..self.drawing
                },
                false,
            );
        }
        if ui
            .button(if self.open {
                "Hide controls"
            } else {
                "Show controls"
            })
            .clicked()
        {
            self.open = !self.open;
        }
    }

    pub(super) fn panel(&mut self, ctx: &Context) {
        if !self.open {
            return;
        }
        SidePanel::right("conformal_controls")
            .exact_width(286.)
            .resizable(false)
            .frame(
                Frame::new()
                    .fill(CREAM)
                    .inner_margin(Margin::symmetric(19, 12)),
            )
            .show(ctx, |ui| {
                ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        self.actions(ui);
                        self.layers(ui);
                        self.sliders(ui);
                        ui.add_space(5.);
                        ui.separator();
                        ui.add_space(5.);
                        self.files(ui);
                    });
            });
    }

    fn actions(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing = vec2(7., 4.);
        let current = self.mapping().family;
        let families = Family::ALL;
        let index = families.iter().position(|f| *f == current).unwrap();
        let mut chosen = current;
        let arrow = |ui: &mut Ui, dir: f32, tip: &str| {
            let response = ui.add_sized([30., 30.], Button::new("")).on_hover_text(tip);
            let centre = response.rect.center();
            ui.painter().add(Shape::line(
                vec![
                    centre + vec2(-2.5 * dir, -5.),
                    centre + vec2(2.5 * dir, 0.),
                    centre + vec2(-2.5 * dir, 5.),
                ],
                Stroke::new(1.7_f32, BLACK),
            ));
            response.clicked()
        };
        ui.horizontal(|ui| {
            ui.spacing_mut().interact_size.y = 30.;
            if arrow(ui, -1., "Previous map") {
                chosen = families[(index + families.len() - 1) % families.len()];
            }
            ComboBox::from_id_salt("conformal_map")
                .width(ui.available_width() - 38.)
                .selected_text(RichText::new(current.title()).size(17.).strong())
                .show_ui(ui, |ui| {
                    for family in families {
                        ui.selectable_value(
                            &mut chosen,
                            family,
                            format!("{}  ·  {}", family.title(), family.method()),
                        );
                    }
                });
            if arrow(ui, 1., "Next map") {
                chosen = families[(index + 1) % families.len()];
            }
        });
        if chosen != current {
            self.select(chosen);
        }
        let preset = Drawing {
            map: chosen.preset(),
            ivory: true,
        };
        ui.add_space(3.);
        let width = ui.available_width();
        if ui
            .add_sized(
                [width, 32.],
                Button::new(RichText::new("New variation").color(CREAM).strong()).fill(BLACK),
            )
            .clicked()
        {
            let mut next = self.drawing;
            loop {
                self.variation = self.variation % 1_000_000 + 1;
                next.vary(self.variation);
                if next != self.drawing {
                    break;
                }
            }
            self.edit(next, false);
        }
        ui.horizontal(|ui| {
            let size = vec2((width - 14.) / 3., 25.);
            if ui
                .add_enabled(!self.undo.is_empty(), Button::new("Undo").min_size(size))
                .clicked()
            {
                self.redo.push(self.drawing);
                self.drawing = self.undo.pop().unwrap();
            }
            if ui
                .add_enabled(!self.redo.is_empty(), Button::new("Redo").min_size(size))
                .clicked()
            {
                self.undo.push(self.drawing);
                self.drawing = self.redo.pop().unwrap();
            }
            if ui
                .add_enabled(self.drawing != preset, Button::new("Reset").min_size(size))
                .on_hover_text("Restore this map’s original drawing and paper")
                .clicked()
            {
                self.edit(preset, false);
            }
        });
    }
    fn layers(&mut self, ui: &mut Ui) {
        let mut next = self.drawing;
        let m = &mut next.map;
        ui.add_space(5.);
        ui.separator();
        ui.horizontal(|ui| {
            ui.label(RichText::new("LAYERS").monospace().color(RED).strong());
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ComboBox::from_id_salt("underlay")
                    .width(177.)
                    .selected_text(format!(
                        "Underlay  ·  {}",
                        m.underlay.map_or("Off", Family::title)
                    ))
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut m.underlay, None, "Off");
                        for family in Family::ALL {
                            ui.selectable_value(&mut m.underlay, Some(family), family.title());
                        }
                    })
                    .response
                    .on_hover_text("Add a fine field beneath the four ink layers");
            });
        });
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.;
            let size = vec2((ui.available_width() - 12.) / 4., 26.);
            for (i, label) in m.family.layers().into_iter().enumerate() {
                let bit = 1 << i;
                let shown = m.layers & bit != 0;
                let button = Button::new(label).selected(shown).min_size(size);
                if ui
                    .add_enabled(m.layers != bit, button)
                    .on_hover_text("Toggle ink layer")
                    .clicked()
                {
                    m.layers ^= bit;
                }
            }
        });
        if self.drawing != next {
            self.edit(next, false);
        }
    }

    fn sliders(&mut self, ui: &mut Ui) {
        let mut next = self.drawing;
        let mut dragging = false;
        let family = next.map.family;
        let labels = family.labels();
        for (index, c) in next.controls().into_iter().enumerate() {
            let section = match index {
                0 => Some(("MAP", family.method())),
                2 => Some(("STRUCTURE", "")),
                6 => Some(("COMPOSITION", "")),
                _ => None,
            };
            if let Some((label, detail)) = section {
                ui.add_space(7.);
                ui.separator();
                ui.add_space(2.);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(label).monospace().color(RED).strong());
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.monospace(detail);
                    });
                });
            }
            ui.push_id(index, |ui| {
                ui.spacing_mut().item_spacing.y = 1.;
                ui.horizontal(|ui| {
                    let label = match index {
                        0..=5 => labels[index],
                        6 => "Rotation (rad)",
                        _ => c.label,
                    };
                    ui.label(label);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let r = ui.add(
                            DragValue::new(c.value)
                                .fixed_decimals(c.precision)
                                .speed(10_f64.powi(-(c.precision as i32)))
                                .range(c.range.clone()),
                        );
                        dragging |= r.dragged();
                    });
                });
                ui.spacing_mut().slider_width = ui.available_width();
                ui.visuals_mut().selection.bg_fill = RED;
                ui.spacing_mut().slider_rail_height = 4.;
                ui.visuals_mut().widgets.inactive.bg_fill = BASE;
                ui.visuals_mut().widgets.inactive.fg_stroke = Stroke::new(1.8_f32, BLACK);
                ui.visuals_mut().handle_shape = style::HandleShape::Circle;
                let r = ui.add(
                    Slider::new(c.value, c.range)
                        .fixed_decimals(c.precision)
                        .show_value(false)
                        .trailing_fill(true)
                        .smart_aim(false),
                );
                dragging |= r.dragged();
            });
        }
        self.edit(next, dragging);
    }

    fn files(&mut self, ui: &mut Ui) {
        if self.saving.as_ref().is_some_and(|task| task.is_finished()) {
            self.message = match self.saving.take().unwrap().join() {
                Ok(Ok(id)) => format!("Saved drawing {id}"),
                Ok(Err(e)) => format!("Save failed — {e}"),
                Err(_) => "Save failed".into(),
            };
        }
        let busy = self.saving.is_some();
        let width = ui.available_width();
        let label = if busy { "Saving…" } else { "Save drawing" };
        if ui
            .add_enabled_ui(!busy, |ui| ui.add_sized([width, 30.], Button::new(label)))
            .inner
            .on_hover_text("Save the complete print as PNG, SVG and plot paths with its settings")
            .clicked()
        {
            let drawing = self.drawing;
            self.message.clear();
            self.saving = Some(thread::spawn(move || {
                save(&folder(), drawing).map_err(|e| e.to_string())
            }));
        }
        ComboBox::from_id_salt("saved_drawings")
            .width(width)
            .selected_text("Open saved drawing")
            .show_ui(ui, |ui| {
                let items = saved(&folder());
                if items.is_empty() {
                    ui.weak("No saved drawings yet");
                }
                for (id, item) in items {
                    let paper = if item.ivory { "Ivory" } else { "Carbon" };
                    if ui
                        .selectable_label(
                            self.drawing == item,
                            format!("{id:04}   /   {}   /   {paper}", item.map.family.title()),
                        )
                        .clicked()
                    {
                        self.edit(item, false);
                    }
                }
            });
        if !self.message.is_empty() {
            ui.label(&self.message);
        }
        if folder().is_dir() && ui.link("Show exports").clicked() {
            let opener = if cfg!(target_os = "macos") {
                "open"
            } else if cfg!(windows) {
                "explorer"
            } else {
                "xdg-open"
            };
            if let Err(error) = std::process::Command::new(opener).arg(folder()).status() {
                self.message = format!("Could not open exports — {error}");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dragging_a_slider_updates_before_release() {
        let mut editor = Editor::default();
        let ctx = Context::default();
        let render = |e: &mut Editor, events| {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200., 960.))),
                events,
                ..Default::default()
            };
            ctx.run(input, |ctx| e.panel(ctx))
        };
        let _ = render(&mut editor, vec![]);
        let frame = render(&mut editor, vec![]);
        let handles: Vec<_> = frame
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                Shape::Circle(c) => Some(c.center),
                _ => None,
            })
            .collect();
        assert_eq!(handles.len(), 8);
        let p = handles[0];
        let press = |pos, pressed| Event::PointerButton {
            pos,
            pressed,
            button: PointerButton::Primary,
            modifiers: Modifiers::NONE,
        };
        let _ = render(&mut editor, vec![Event::PointerMoved(p), press(p, true)]);
        let q = p + vec2(35., 0.);
        let _ = render(&mut editor, vec![Event::PointerMoved(q)]);
        let first = editor.mapping().real;
        assert!(first > 0.2);
        let end = q + vec2(35., 0.);
        let _ = render(&mut editor, vec![Event::PointerMoved(end)]);
        assert!(editor.mapping().real > first);
        let _ = render(&mut editor, vec![press(end, false)]);
        assert_eq!(editor.undo, [ORIGINAL]);
        assert_eq!(editor.mapping().imaginary, ORIGINAL.map.imaginary);
    }

    #[test]
    fn legacy_and_layered_saves_share_the_gallery() {
        let text = ORIGINAL.settings();
        let legacy = text.split_once("Map = ").unwrap().0;
        assert_eq!(Drawing::parse(legacy), Some(ORIGINAL));
        for family in Family::ALL {
            let mut d = Drawing {
                map: family.preset(),
                ivory: false,
            };
            d.map.layers = 0b1010;
            d.map.underlay = Some(Family::Sine);
            d.vary(22);
            assert_eq!(Drawing::parse(&d.settings()), Some(d));
            assert_eq!(d.map.family, family);
            assert_eq!(d.map.layers, 0b1010);
            assert_eq!(d.map.underlay, Some(Family::Sine));
        }
        assert!(Drawing::parse(&text.replace("Layers = 15", "Layers = 0")).is_none());
        assert!(Drawing::parse(&text.replace("Map = contracorriente", "Map = ???")).is_none());
    }

    #[test]
    fn gesture_is_one_edit_and_settings_round_trip() {
        let mut editor = Editor::default();
        for i in 1..=64 {
            let mut d = ORIGINAL;
            d.vary(i);
            d.ivory = i % 2 == 0;
            assert_eq!(Drawing::parse(&d.settings()), Some(d));
            editor.edit(d, true);
        }
        editor.edit(editor.drawing, false);
        assert_eq!(editor.undo, [ORIGINAL]);
        editor.edit(ORIGINAL, false);
        assert_eq!(editor.undo.len(), 2);
        assert!(
            Drawing::parse(&ORIGINAL.settings().replace("Real = 0.01", "Real = NaN")).is_none()
        );
    }

    #[test]
    fn slider_limits_are_safe_for_the_surface() {
        let original = PIECES[CONTRACORRIENTE];
        let mut d = ORIGINAL;
        for index in 0..d.controls().len() {
            for high in [true, false] {
                d = ORIGINAL;
                let c = &mut d.controls()[index];
                *c.value = if high {
                    *c.range.end()
                } else {
                    *c.range.start()
                };
                assert_eq!(Drawing::parse(&d.settings()), Some(d));
                let piece = original.with_mapping(d.map);
                // A central wet patch may be empty near a wide opening.
                let mut plot = piece.replay(piece.extent() * 0.5);
                while plot.pending() {
                    plot.advance(|_, a, b, dt| {
                        assert!(a.into_iter().chain(b).all(f32::is_finite));
                        assert!(dt.is_finite() && dt > 0.);
                    });
                }
            }
        }
    }

    #[test]
    #[ignore = "requires a GPU"]
    fn save_and_reopen() {
        let root = std::env::temp_dir().join(format!("cotton-save-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let mut d = ORIGINAL;
        d.vary(2);
        d.ivory = false;
        assert_eq!(save(&root, d).unwrap(), "0001");
        assert_eq!(saved(&root), [(1, d)]);
        let dir = root.join("0001");
        let svg = fs::read_to_string(dir.join("contracorriente.svg")).unwrap();
        assert!(svg.contains("#f7f3ed"));
        assert!(svg.contains("stroke=\"#595452\""));
        let plot = fs::read_to_string(dir.join("contracorriente.plot")).unwrap();
        assert_eq!(svg.matches("<path ").count(), plot.lines().count() - 1);
        assert!(dir.join("contracorriente.png").metadata().unwrap().len() > 10000);
        fs::remove_dir_all(&root).unwrap();
    }
}
