#[cfg(feature = "desktop")]
mod desktop;
#[cfg(feature = "desktop")]
mod gpu;
mod microscope;
mod model;
mod network;
mod paper;
mod render;
mod study;
#[cfg(feature = "desktop")]
mod upload;
mod volume;

#[cfg(feature = "desktop")]
use gpu::studio::Start;
use model::*;
use render::*;
use std::{fs, io::Write, path::Path};
use study::*;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    match args.as_slice() {
        #[cfg(feature = "desktop")]
        [flag, dir, track] if flag == "--art-views" =>
            gpu::works::views(Path::new(dir), Path::new(track))?,
        #[cfg(feature = "desktop")]
        [flag, dir, name, marks @ ..] if flag == "--art-frames" && !marks.is_empty() =>
            gpu::works::frames(Path::new(dir), name, marks)?,
        #[cfg(feature = "desktop")]
        [flag, dir] if flag == "--conformal" => gpu::works::export_studies(Path::new(dir))?,
        #[cfg(feature = "desktop")]
        [flag] if flag == "--conformal" => gpu::studio::run(Start::Conformal),
        #[cfg(feature = "desktop")]
        [flag] if flag == "--contracorriente" => gpu::studio::run(Start::Contracorriente),
        #[cfg(feature = "desktop")]
        [flag, dir] if flag == "--contracorriente" => gpu::works::export(Path::new(dir))?,
        #[cfg(feature = "desktop")]
        [flag, dir] if flag == "--art-animation" => gpu::works::animate(Path::new(dir), None)?,
        #[cfg(feature = "desktop")]
        [flag, dir, name] if flag == "--art-animation" => gpu::works::animate(Path::new(dir), Some(name))?,
        #[cfg(feature = "desktop")]
        [flag, dir] if flag == "--art-proof" || flag=="--art-preview" => gpu::works::proof(Path::new(dir), flag=="--art-proof")?,
        #[cfg(feature = "desktop")]
        [flag, dir] if flag == "--scan-proof" => gpu::scan::proof(Path::new(dir))?,
        #[cfg(feature = "desktop")]
        [flag, dir] if flag == "--gpu-proof" => gpu::proof(Path::new(dir))?,
        [flag, dir] if flag == "--micro-proof" => microscope::proof(Path::new(dir))?,
        [flag, dir] if flag == "--proof" => proof(Path::new(dir))?,
        #[cfg(feature = "desktop")]
        [flag] if flag=="--art-studio"=>gpu::studio::run(Start::Art),
        #[cfg(feature = "desktop")]
        [] => gpu::studio::run(Start::Desk),
        #[cfg(feature = "desktop")]
        [flag] if flag == "--microscope" => gpu::studio::run(Start::Microscope),
        #[cfg(feature = "desktop")]
        [flag] if flag == "--scan-study" => gpu::studio::run(Start::ScanStudy),
        #[cfg(feature = "desktop")]
        [flag] if flag == "--cpu" => desktop::run(false),
        #[cfg(feature = "desktop")]
        [flag] if flag == "--cpu-microscope" => desktop::run(true),
        _ => return Err("Usage: cotton [--microscope | --gpu-proof DIR | --art-studio | --conformal [DIR] | --contracorriente [DIR] | --art-proof DIR | --art-preview DIR | --art-animation DIR [NAME] | --art-frames DIR NAME MARK... | --art-views DIR TRACK.csv | --scan-proof DIR | --scan-study | --cpu | --cpu-microscope | --proof DIR | --micro-proof DIR]".into()),
    }
    Ok(())
}

fn proof(dir: &Path) -> Result<(), Box<dyn std::error::Error>> {
    fs::create_dir_all(dir)?;
    let mut sheet = Sheet::with_network(137);
    let mut pixels = vec![];
    let mut csv = fs::File::create(dir.join("speed.csv"))?;
    writeln!(
        csv,
        "ink,speed_mm_s,age_after_plot_s,width_mm,film_nl,pores_nl,core_nl,bound_water_nl,colour_equiv_nl"
    )?;
    for (study, name) in STUDIES {
        sheet.clear();
        let mut plot = Plot::new(study, PENS[0], 2000. / 60.);
        while plot.pending() {
            plot.step(&mut sheet);
        }
        let stem = name.to_lowercase().replace(' ', "-");
        println!(
            "{name}  {:.3} s  {:.2} nL deposited",
            sheet.ticks as f32 * DT,
            sheet.budget.supplied.iter().sum::<f64>()
        );
        render(&sheet, Mode::Print, &mut pixels);
        save(&dir.join(format!("{stem}.png")), &pixels)?;
        if study == Study::Rewet {
            for _ in 0..600 {
                sheet.tick();
            }
            render(&sheet, Mode::Print, &mut pixels);
            save(&dir.join("rewet-5s.png"), &pixels)?;
        }
        if study == Study::Speed {
            for (mode, label) in MODES.into_iter().skip(1) {
                render(&sheet, mode, &mut pixels);
                save(
                    &dir.join(format!("speed-{}.png", label.to_lowercase())),
                    &pixels,
                )?;
            }
            let mut elapsed = 0;
            for time in [0, 1, 5, 15, 60] {
                while elapsed < time * 120 {
                    if !sheet.drying() {
                        break;
                    }
                    sheet.tick();
                    elapsed += 1;
                }
                measure(&sheet, time, &mut csv)?;
            }
            render(&sheet, Mode::Print, &mut pixels);
            save(&dir.join("speed-60s.png"), &pixels)?;
        }
    }
    Ok(())
}

// Nine 6 x 4 mm windows. Width averages columns in the central millimetre,
// at a fixed shade-independent threshold of 0.5 µm equivalent colour.
fn measure(sheet: &Sheet, time: u32, csv: &mut impl Write) -> std::io::Result<()> {
    for (row, ink) in NAMES.iter().enumerate() {
        for (col, speed) in [10, 25, 50].iter().enumerate() {
            let mut sums = [0f64; 5];
            let mut width = 0.;
            let mut samples = 0;
            for u in W / 4 + col * W / 6..W / 4 + (col + 1) * W / 6 {
                let centre = 12.4 + 5.55 * col as f32;
                let measure = (((u as f32 + 0.5) * DX) - centre).abs() <= 0.5;
                if measure {
                    samples += 1;
                }
                for v in H / 4 + row * H / 6..H / 4 + (row + 1) * H / 6 {
                    let c = sheet.sample(v * W + u);
                    let m = c.color(row);
                    if measure && m >= 0.5 {
                        width += DX;
                    }
                    for (s, x) in sums.iter_mut().zip([
                        c.film.volume(),
                        c.pores.volume(),
                        c.core.volume(),
                        c.bound,
                        m,
                    ]) {
                        *s += (x * AREA) as f64;
                    }
                }
            }
            write!(csv, "{ink},{speed},{time},{:.4}", width / samples as f32)?;
            for s in sums {
                write!(csv, ",{s:.6}")?;
            }
            writeln!(csv)?;
        }
    }
    Ok(())
}
