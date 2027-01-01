use crate::{
    model::*,
    paper::{HEIGHT, SCALE, WIDTH},
};
#[cfg(not(target_arch = "wasm32"))]
use rayon::prelude::*;
#[cfg(not(target_arch = "wasm32"))]
use std::{fs::File, io::BufWriter, path::Path};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Print,
    Surface,
    Pores,
    Fibre,
    Core,
    Fixed,
}
pub const MODES: [(Mode, &str); 6] = [
    (Mode::Print, "Paper"),
    (Mode::Surface, "Film"),
    (Mode::Pores, "Pores"),
    (Mode::Fibre, "Fibres"),
    (Mode::Core, "Core"),
    (Mode::Fixed, "Fixed"),
];

#[cfg(not(target_arch = "wasm32"))]
pub fn save(path: &Path, pixels: &[u8]) -> Result<(), Box<dyn std::error::Error>> {
    save_size(path, pixels, WIDTH, HEIGHT)
}

#[cfg(not(target_arch = "wasm32"))]
pub fn save_size(
    path: &Path,
    pixels: &[u8],
    w: usize,
    h: usize,
) -> Result<(), Box<dyn std::error::Error>> {
    let mut encoder = png::Encoder::new(BufWriter::new(File::create(path)?), w as u32, h as u32);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_compression(png::Compression::Fast);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(pixels)?;
    writer.finish()?;
    Ok(())
}

pub fn shade(c: Cell, mode: Mode) -> [f32; 3] {
    if mode != Mode::Print {
        let value = match mode {
            Mode::Surface => c.film.volume() / 12.,
            Mode::Pores => c.pores.volume() / 12.,
            Mode::Core => c.core.volume() / 12.,
            Mode::Fibre => c.bound / 12.,
            Mode::Fixed => c.fixed.iter().chain(&c.buried).sum::<f32>() / 12.,
            _ => unreachable!(),
        }
        .clamp(0., 1.)
        .sqrt();
        let palette = [
            [24., 29., 35.],
            [28., 109., 139.],
            [82., 197., 183.],
            [253., 221., 116.],
            [255., 251., 235.],
        ];
        let idx = ((value * 4.) as usize).min(3);
        return std::array::from_fn(|k| {
            palette[idx][k] + (palette[idx + 1][k] - palette[idx][k]) * (value * 4. - idx as f32)
        });
    }
    // Effective optical paths: shallow colour is visible through diffuse
    // backscatter, deeply penetrated colour is masked by the sheet.
    let load: [f32; N] = std::array::from_fn(|k| {
        c.film.color[k]
            + 0.91 * c.pores.color[k]
            + c.fixed[k]
            + 0.33 * (c.core.color[k] + c.buried[k])
    });
    reflectance(load, c.film.volume(), c.pores.volume(), c.bound)
}

pub const WHITE: [f32; 3] = [251., 249., 243.];
// RGB optical depth per effective µm. The last three inks use the
// relative colour of single bands in Grid Deformations 04 as targets.
pub fn reflectance(load: [f32; N], film: f32, pores: f32, bound: f32) -> [f32; 3] {
    if film + pores + bound == 0. && load == [0.; N] {
        return WHITE;
    }
    let wet = (film * 0.13 + pores * 0.06 + bound * 0.025).min(1.);
    let glint = 0.009 * (film / 10.).min(1.);
    let absorb = [
        [0.98, 1.01, 1.00],
        [0.78, 0.49, 0.125],
        [0.009, 0.225, 0.42],
        [0.292, 0.086, 0.016],
        [0.024, 0.092, 0.401],
        [0.033, 0.70, 0.385],
    ];
    std::array::from_fn(|k| {
        let tau = (0..N).map(|i| load[i] * absorb[i][k]).sum::<f32>();
        let reflected = (0.0035 + 0.9965 * (-tau).exp()) * (1. - 0.15 * wet) + glint;
        WHITE[k] * reflected.powf(1. / 2.2)
    })
}

pub struct Patch {
    pub x: usize,
    pub y: usize,
    pub w: usize,
    pub h: usize,
    pub rgba: Vec<u8>,
}
pub fn patches(sheet: &Sheet, mode: Mode, full: bool) -> Vec<Patch> {
    #[cfg(target_arch = "wasm32")]
    let strips = sheet.changes.0.iter();
    #[cfg(not(target_arch = "wasm32"))]
    let strips = sheet.changes.0.par_iter();
    strips
        .enumerate()
        .filter_map(|(strip, &range)| {
            let (left, right) = if full { (0, W) } else { range };
            if left >= right {
                return None;
            }
            let x0 = left.saturating_sub(1);
            let x1 = (right + 1).min(W);
            let y0 = (strip * STRIP).saturating_sub(1);
            let y1 = ((strip + 1) * STRIP + 1).min(H);
            let w = (x1 - x0) * SCALE;
            let h = (y1 - y0) * SCALE;
            let stride = x1 - x0 + 2;
            let mut colors = Vec::with_capacity((h / SCALE + 2) * stride);
            for y in y0..=y1 + 1 {
                let row = y.saturating_sub(1).min(H - 1) * W;
                for x in x0..=x1 + 1 {
                    colors.push(shade(
                        sheet.sample(row + x.saturating_sub(1).min(W - 1)),
                        mode,
                    ));
                }
            }
            let mut rgba = vec![255; w * h * 4];
            let relief = &sheet.paper.relief;
            for y in y0 * SCALE..y1 * SCALE {
                let row = (y / SCALE - y0 + 1) * stride;
                let other = if y % 2 == 0 {
                    row - stride
                } else {
                    row + stride
                };
                for x in x0 * SCALE..x1 * SCALE {
                    let i = y * WIDTH + x;
                    let u = x / SCALE - x0 + 1;
                    let v = if x % 2 == 0 { u - 1 } else { u + 1 };
                    let mut light = if mode == Mode::Print {
                        let left = relief[i.saturating_sub(1)];
                        let above = relief[i.saturating_sub(WIDTH)];
                        let right = relief[(i + 1).min(WIDTH * HEIGHT - 1)];
                        let below = relief[(i + WIDTH).min(WIDTH * HEIGHT - 1)];
                        let z = relief[i];
                        let slope = 0.56 * (right - left) + 0.38 * (below - above);
                        1. + sheet.stock.tooth * (0.144 * slope + 0.052 * z - 0.09 * slope * slope)
                    } else {
                        1.
                    };
                    // Raised fibres scatter more light through a thin deposit.
                    if mode == Mode::Print {
                        let coverage = (1. - colors[row + u][1] / WHITE[1]).max(0.);
                        light += coverage
                            * sheet.stock.tooth
                            * 0.37
                            * (relief[i] - sheet.paper.cells[y / SCALE * W + x / SCALE].height);
                    }
                    for k in 0..3 {
                        let sample = |r: usize| 0.75 * colors[r + u][k] + 0.25 * colors[r + v][k];
                        let channel = 0.75 * sample(row) + 0.25 * sample(other);
                        rgba[4 * ((y - y0 * SCALE) * w + x - x0 * SCALE) + k] =
                            (channel * light + 0.5).clamp(0., 255.) as u8;
                    }
                }
            }
            Some(Patch {
                x: x0 * SCALE,
                y: y0 * SCALE,
                w,
                h,
                rgba,
            })
        })
        .collect()
}

pub fn render(sheet: &Sheet, mode: Mode, pixels: &mut Vec<u8>) {
    pixels.resize(WIDTH * HEIGHT * 3, 0);
    for patch in patches(sheet, mode, true) {
        for (row, rgba) in patch.rgba.chunks_exact(patch.w * 4).enumerate() {
            let offset = 3 * ((patch.y + row) * WIDTH + patch.x);
            for (dst, src) in pixels[offset..offset + 3 * patch.w]
                .as_chunks_mut::<3>()
                .0
                .iter_mut()
                .zip(rgba.as_chunks::<4>().0)
            {
                dst.copy_from_slice(&src[..3]);
            }
        }
        debug_assert_eq!(patch.rgba.len(), patch.w * patch.h * 4);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn strip_updates_match_complete_render_across_boundaries() {
        let mut s = Sheet::new(137);
        let mut full = vec![];
        render(&s, Mode::Print, &mut full);
        let mut incremental = full.clone();
        s.stroke(PENS[0], [31., 9.54], [32., 9.66], DT);
        s.tick();
        for p in patches(&s, Mode::Print, false) {
            for (i, c) in p.rgba.as_chunks::<4>().0.iter().enumerate() {
                let d = 3 * ((p.y + i / p.w) * WIDTH + p.x + i % p.w);
                incremental[d..d + 3].copy_from_slice(&c[..3]);
            }
        }
        render(&s, Mode::Print, &mut full);
        assert!(incremental == full);
    }
}
