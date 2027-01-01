//! Single-threaded WebAssembly entry points. No DOM, network or filesystem access.
#![allow(dead_code)]
mod gpu;
#[path = "../src/model.rs"]
mod model;
#[path = "../src/network.rs"]
mod network;
#[path = "../src/paper.rs"]
mod paper;
#[path = "../src/render.rs"]
mod render;

use model::{PENS, Sheet};
use paper::{HEIGHT, WIDTH};
use std::cell::RefCell;

thread_local! {
    static WET: RefCell<Sheet> = RefCell::new(Sheet::new(137));
    static IMAGE: RefCell<Vec<u8>> = RefCell::new(vec![255; WIDTH*HEIGHT*4]);
}

#[unsafe(no_mangle)]
pub extern "C" fn stroke(
    tool: usize,
    diameter: f32,
    flow: f32,
    x: f32,
    y: f32,
    u: f32,
    v: f32,
    dt: f32,
) {
    WET.with_borrow_mut(|s| {
        let mut pen = PENS[tool.min(2)];
        pen.diameter = diameter;
        pen.flow *= flow;
        let point = |a: f32, b: f32| [a * model::SIZE[0], b * model::SIZE[1]];
        s.stroke(pen, point(x, y), point(u, v), dt);
    });
}

#[unsafe(no_mangle)]
pub extern "C" fn clear_sheet() {
    WET.with_borrow_mut(Sheet::clear);
}

#[unsafe(no_mangle)]
pub extern "C" fn wet_frame(
    ticks: u32,
    mode: usize,
    full: bool,
    sizing: f32,
    humidity: f32,
    tooth: f32,
) -> *const u8 {
    WET.with_borrow_mut(|sheet| {
        IMAGE.with_borrow_mut(|image| {
            sheet.stock.sizing = sizing;
            sheet.stock.humidity = humidity;
            sheet.stock.tooth = tooth;
            for _ in 0..ticks.min(6) {
                if !sheet.drying() {
                    break;
                }
                sheet.tick();
            }
            for patch in render::patches(sheet, render::MODES[mode.min(5)].0, full) {
                for (row, rgba) in patch.rgba.chunks_exact(patch.w * 4).enumerate() {
                    let start = ((patch.y + row) * WIDTH + patch.x) * 4;
                    image[start..start + rgba.len()].copy_from_slice(rgba);
                }
            }
            sheet.changes = model::Changes::default();
            image.as_ptr()
        })
    })
}
#[unsafe(no_mangle)]
pub extern "C" fn drying() -> bool {
    WET.with_borrow(Sheet::drying)
}
