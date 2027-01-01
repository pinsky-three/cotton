// Compile the desktop plot parser, six charts, motion planner and tile lists as-is.
use glam::Vec2;
use std::cell::RefCell;
#[path = "../src/gpu/works/contracorriente.rs"]
mod contracorriente;
use contracorriente::{Family, Mapping};
include!("../src/gpu/works/geometry.rs");
mod animation {
    use super::{Mark, TILE, W};
    include!("../src/gpu/works/schedule.rs");
}

#[derive(Default)]
struct Proof {
    info: [f32; 4],
    bins: Bins,
    paths: Vec<f32>,
}
thread_local! {
    static PROOF: RefCell<Proof> = RefCell::default();
    static PRESET: RefCell<[f32; 9]> = RefCell::default();
}

#[unsafe(no_mangle)]
pub extern "C" fn preset(index: usize) -> *const f32 {
    let m = Family::ALL[index.min(5)].preset();
    PRESET.with_borrow_mut(|p| {
        *p = [
            m.real,
            m.imaginary,
            m.twist,
            m.inner,
            m.outer,
            m.phase,
            m.rotation,
            m.scale,
            m.underlay.map_or(-1., |f| f as u8 as f32),
        ];
        p.as_ptr()
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn prepare(
    index: usize,
    layers: u8,
    under: usize,
    real: f32,
    imaginary: f32,
    twist: f32,
    inner: f32,
    outer: f32,
    phase: f32,
    rotation: f32,
    scale: f32,
    gpu: bool,
) {
    let piece = if index < 2 {
        PIECES[index]
    } else {
        PIECES[CONTRACORRIENTE].with_mapping(Mapping {
            family: Family::ALL[(index - 2).min(5)],
            layers,
            underlay: Family::ALL.get(under).copied(),
            real,
            imaginary,
            twist,
            inner,
            outer,
            phase,
            rotation,
            scale,
        })
    };
    let marks = piece.marks();
    let mut proof = Proof {
        info: [
            piece.extent().y,
            piece.mm(),
            piece.dpi as f32,
            animation::PITCH,
        ],
        ..Default::default()
    };
    if gpu {
        proof.bins = Bins::new(&marks);
    }
    // Retain one compact copy for SVG export and browsers without WebGPU.
    for (m, motion) in marks.iter().zip(animation::schedule(&marks)) {
        let t0 = motion.intervals[0][0];
        let t1 = motion.intervals.last().unwrap()[1];
        proof.paths.extend([
            m.ink as f32,
            m.width,
            m.layer as f32,
            t0,
            t1,
            m.points.len() as f32,
        ]);
        for p in &m.points {
            proof.paths.extend(p.to_array());
        }
    }
    PROOF.set(proof);
}

// Byte ranges are borrowed only until prepare() runs again. The browser copies
// them into GPU buffers before yielding, so memory growth can't detach live views.
fn region(index: usize) -> (usize, usize) {
    fn data<T>(v: &[T]) -> (usize, usize) {
        (v.as_ptr() as usize, std::mem::size_of_val(v))
    }
    PROOF.with_borrow(|p| match index {
        0 => data(&p.info),
        1 => data(&p.bins.tiles),
        2 => data(&p.bins.spans),
        3 => data(&p.bins.edges),
        5 => data(&p.bins.passes),
        6 => data(&p.paths),
        _ => (0, 0),
    })
}
#[unsafe(no_mangle)]
pub extern "C" fn pointer(index: usize) -> usize {
    region(index).0
}
#[unsafe(no_mangle)]
pub extern "C" fn bytes(index: usize) -> usize {
    region(index).1
}
