//! Edition exports. The SVG contains the pen trajectories grouped by layer.
//! The ivory print uses the dry renderer and carbon runs through transport.
use super::{CONTRACORRIENTE, PIECES, Piece, Vec2, W, print_png, proof_device};
use crate::{
    gpu::{Brush, Controls, Engine},
    model::CENTER,
};
use std::{
    fs::{self, File},
    io::{BufWriter, Write},
    path::Path,
};
use wgpu::{Device, Queue};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

pub fn export_studies(dir: &Path) -> Result<()> {
    let (d, q) = proof_device()?;
    for piece in super::studies() {
        let folder = dir.join(piece.name);
        fs::create_dir_all(&folder)?;
        vectors(&piece, &folder, true)?;
        print_png(&d, &q, &folder, &piece, false, true)?;
        print_png(&d, &q, &folder, &piece, true, true)?;
    }
    Ok(())
}

pub fn export(dir: &Path) -> Result<()> {
    fs::create_dir_all(dir)?;
    let piece = &PIECES[CONTRACORRIENTE];
    vectors(piece, dir, true)?;
    let (d, q) = proof_device()?;
    print_png(&d, &q, dir, piece, false, true)?;
    print_png(&d, &q, dir, piece, true, true)?;
    carbon(&d, &q, piece, dir)
}

// Studio saves the complete dry print, independent of the viewport or
// playback cursor. The slower transport edition is a separate CLI operation.
pub(in crate::gpu) fn save_drawing(piece: &Piece, dir: &Path, ivory: bool) -> Result<()> {
    vectors(piece, dir, ivory)?;
    let (d, q) = proof_device()?;
    print_png(&d, &q, dir, piece, true, ivory)
}

fn vectors(piece: &Piece, dir: &Path, ivory: bool) -> Result<()> {
    let stock = if ivory { "#0a0b17" } else { "#f7f3ed" };
    let mapping = piece.mapping().expect("edition requires a chart");
    let title = mapping.family.title();
    let stem = dir.join(piece.name);
    let mut svg = BufWriter::new(File::create(stem.with_extension("svg"))?);
    let mut plot = BufWriter::new(File::create(stem.with_extension("plot"))?);
    writeln!(plot, "# {title} | carbon | square, {W} units per side")?;
    writeln!(
        svg,
        r##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:inkscape="http://www.inkscape.org/namespaces/inkscape" width="150mm" height="150mm" viewBox="0 0 {W} {W}">
<title>{title}</title>
<rect width="100%" height="100%" fill="{stock}"/>"##
    )?;
    let mut current = None;
    for m in piece.marks() {
        if current != Some(m.layer) {
            if current.is_some() {
                writeln!(svg, "</g>")?;
            }
            current = Some(m.layer);
            let label = if m.layer == 4 {
                format!("Underlay · {}", mapping.underlay.unwrap().title())
            } else {
                mapping.family.layers()[m.layer as usize].to_owned()
            };
            writeln!(
                svg,
                r##"<g id="ink-{}" inkscape:groupmode="layer" inkscape:label="{label}" fill="none" stroke="#f4f0e6" stroke-linecap="round" stroke-linejoin="round">"##,
                m.layer
            )?;
        }
        write!(svg, r#"<path stroke-width="{:.3}" "#, m.width)?;
        if ivory {
            let opacity = 1. - (m.ink >> 16) as f32 / 255.;
            write!(svg, r#"stroke-opacity="{opacity:.3}" "#)?;
        } else {
            write!(svg, r##"stroke="#{:06x}" "##, m.ink)?;
        }
        write!(svg, r#"d="M"#)?;
        write!(plot, "{:06x} {:.3}", m.ink, m.width)?;
        for p in m.points {
            write!(svg, " {:.3},{:.3}", p.x, p.y)?;
            write!(plot, " {:.3},{:.3}", p.x, p.y)?;
        }
        writeln!(svg, "\"/>")?;
        writeln!(plot)?;
    }
    if current.is_some() {
        writeln!(svg, "</g>")?;
    }
    writeln!(svg, "</svg>")?;
    svg.flush()?;
    plot.flush()?;
    Ok(())
}

// Each 36 × 24 mm volume contributes its central 30 × 18.75 mm.
// Leave a guard on all sides for the nib footprint and lateral transport.
// Batch the dose before ticking so every tile has the same contact age.
fn carbon(d: &Device, q: &Queue, piece: &Piece, dir: &Path) -> Result<()> {
    const COLS: usize = 5;
    const ROWS: usize = 8;
    const WIDTH: usize = 1408;
    const HEIGHT: usize = 880;
    const SIDE: usize = WIDTH * COLS;
    const TICKS: u32 = 120;
    let mut engine = Engine::new(d, q);
    let mm = piece.mm() * W;
    let field = Vec2::new(mm / COLS as f32, mm / ROWS as f32);
    let path = dir.join("contracorriente-carbon.png");
    let mut png = png::Encoder::new(
        BufWriter::new(File::create(&path)?),
        SIDE as u32,
        SIDE as u32,
    );
    png.set_color(png::ColorType::Rgb);
    png.set_compression(png::Compression::Fast);
    let ppm = (1000. * SIDE as f32 / mm).round() as u32;
    png.set_pixel_dims(Some(png::PixelDimensions {
        xppu: ppm,
        yppu: ppm,
        unit: png::Unit::Meter,
    }));
    png.set_source_srgb(png::SrgbRenderingIntent::Perceptual);
    let mut writer = png.write_header()?;
    let mut stream = writer.stream_writer_with_size(1 << 20)?;
    let mut strip = vec![0u8; 3 * SIDE * HEIGHT];
    for y in 0..ROWS {
        for x in 0..COLS {
            let centre = (Vec2::new(x as f32, y as f32) + 0.5) * field;
            let origin = centre - Vec2::from_array(CENTER);
            let params = Controls {
                frame: [0, WIDTH as u32, HEIGHT as u32, 0],
                camera: [CENTER[0], CENTER[1], field.y * 1.5, 0.],
                view: [field.x / field.y, 0., 0., 0.],
                light: [-0.46, -0.54, 0.7, 0.],
                sheet_offset: [origin.x, origin.y, 0., 0.],
                ..Default::default()
            };
            let mut plot = piece.replay(centre / piece.mm());
            let mut brush = Brush::default();
            while plot.pending() {
                plot.advance(|pen, a, b, dt| brush.stroke(pen, a, b, dt));
            }
            let mut enc = d.create_command_encoder(&Default::default());
            engine.clear(&mut enc);
            engine.encode(&mut enc, q, params, &brush.take(), TICKS);
            engine.render(&mut enc);
            let rgba = engine.read(d, q, enc, (WIDTH * HEIGHT * 4) as u64);
            for (row, src) in rgba.as_chunks::<{ WIDTH * 4 }>().0.iter().enumerate() {
                let offset = (row * SIDE + x * WIDTH) * 3;
                let dest = &mut strip[offset..offset + WIDTH * 3];
                for (px, out) in src
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .zip(dest.as_chunks_mut::<3>().0)
                {
                    out.copy_from_slice(&px[..3]);
                }
            }
        }
        stream.write_all(&strip)?;
        println!("Carbon · strip {} of {ROWS}", y + 1);
    }
    stream.finish()?;
    writer.finish()?;
    println!("{SIDE} × {SIDE} · {}", path.display());
    Ok(())
}
