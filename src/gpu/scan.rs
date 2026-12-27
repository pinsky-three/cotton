//! Scan-matched drawing recipes. Dimensions in mm. No scan pixels are used
//! by the renderer. Each swatch resolves to the existing six colour channels.
use super::*;
use crate::study::Plot;

pub const OLIVE: usize = N;
pub const PEACH: usize = N + 1;
pub const ORANGE: usize = N + 2;
pub const EMERALD: usize = N + 3;
// Matched to the two-band crop using the scanner pitch and image registration.
pub const CROP_CENTRE: Point = [CENTER[0] + 2., CENTER[1] - 0.95];
pub const CROP_SIZE: Point = [18.87, 13.96];

// Split colour only, leaving the alcohol carrier and total load unchanged.
pub fn colour(dose: &mut [f32; 8], ink: usize, load: f32) {
    let (a, b, t) = match ink {
        OLIVE => (3, 4, 0.70),
        EMERALD => (3, 4, 0.36),
        PEACH => (2, 5, 0.018),
        ORANGE => (2, 5, 0.06),
        _ => {
            dose[ink + 2] += load;
            return;
        }
    };
    dose[2 + a] += load * (1. - t);
    dose[2 + b] += load * t;
}
pub fn marker(ink: usize) -> Pen {
    let strength = match ink {
        OLIVE => 0.835,
        PEACH => 0.303,
        ORANGE => 0.70,
        _ => 1.,
    };
    Pen {
        ink,
        strength,
        diameter: 1.60,
        angle: 90.,
        flow: 910.,
        ..PENS[2]
    }
}

fn point(x: f32, y: f32) -> Point {
    [CENTER[0] + x, CENTER[1] + y]
}

// These independent coloured passes can stop short of a contour or run
// over it. They supply solvent and dye, with no clipping at a dark stroke.
fn hatch(plot: &mut Plot, ink: usize, y: f32, x0: f32, x1: f32) {
    if x1 - x0 > 0.26 {
        let pen = Pen {
            diameter: 0.29,
            tip: 0,
            // The band has a lighter dye load than the olive swatch.
            flow: if ink == OLIVE { 174. } else { 201. },
            ..marker(ink)
        };
        plot.line(pen, point(x0 + 0.13, y), point(x1 - 0.13, y), 80.);
    }
}

// The sharp turn in the peach/olive junction is at the centre of this
// 8 mm field. Hatching and outlining exercise the same solver as hand input.
pub fn junction() -> Plot {
    let mut plot = Plot::default();

    let inner = |y: f32| {
        if y < -0.47 {
            1.27 + 0.88 * (y + 0.47) + 0.026 * (y + 0.47).powi(2) - 0.073 * (-4. - y).max(0.)
        } else {
            0.78 - 0.60 * (y + 0.47) + 0.017 * (y + 0.47).powi(2)
        }
    };
    let outer = |y: f32| {
        if y < 2.5 {
            3.07 + 0.26 * y - 0.027 * y * y
        } else {
            3.53 + 0.19 * (y - 2.5)
        }
    };
    let left = |y: f32| -4.10 + 0.46 * y - 0.035 * y.min(0.).powi(2) - 0.11 * (y - 4.8).max(0.);
    let adjacent = |y: f32| {
        at(
            y,
            &[
                (-8., -16.),
                (-2., -12.57),
                (0., -10.44),
                (1., -9.43),
                (3., -8.32),
                (7., -6.61),
            ],
        )
    };
    let far = |y: f32| 8.53 + 0.34 * y - 0.013 * y * y;
    let far_edge = |y: f32| far(y) + 3.48;
    // Both passes meet the same falling baseline, with a small overlap.
    let baseline = |x: f32| {
        at(
            x,
            &[
                (-14., 2.83),
                (-6., 2.6),
                (-3.6, 2.54),
                (-2.3, 2.57),
                (-0.9, 2.55),
                (1.4, 2.46),
                (2.3, 2.42),
                (3.4, 2.45),
                (6.4, 2.3),
                (8.9, 2.24),
                (11., 2.11),
                (14., 2.03),
            ],
        )
    };
    for j in 0..112 {
        let y = -8.28 + j as f32 * 0.14;
        let bleed = 0.20 * ((y + 1.8) * 1.7).cos().max(0.);
        if y < 2.49 {
            let x = if (-0.81..-0.31).contains(&y) {
                0.60 - 0.26 * (y + 0.47)
            } else {
                inner(y)
            };
            hatch(&mut plot, OLIVE, y, x, outer(y) + bleed);
        }
        let band = if y < baseline(far(y)) { OLIVE } else { PEACH };
        hatch(&mut plot, band, y, far(y) - bleed, far_edge(y));
        if y < -0.38 {
            hatch(&mut plot, PEACH, y, adjacent(y), left(y));
        } else if y < 2.49 {
            hatch(&mut plot, PEACH, y, left(y), inner(y));
            hatch(&mut plot, PEACH, y, -14., adjacent(y));
        } else {
            // The two fine contours cross. The white wedge opens again below.
            hatch(&mut plot, PEACH, y, inner(y).max(left(y)), outer(y));
            hatch(&mut plot, PEACH, y, adjacent(y), left(y).min(inner(y)));
        }
    }
    hatch(&mut plot, PEACH, -0.46, -1.35, 0.09);
    hatch(&mut plot, PEACH, -0.50, -0.77, -0.16);
    hatch(&mut plot, PEACH, 2.37, -3.87, -3.09);
    hatch(&mut plot, PEACH, 2.66, -1.38, -0.73);
    // Finish with the dark outlines, including the short overrun at the turn.
    let outline = Pen {
        diameter: 0.302,
        flow: 64.,
        ..PENS[0]
    };
    // The two lower outlines thin out below the horizontal crossing.
    for (y0, y1, diameter, f) in [
        (-8.3, 2.63, 0.27, &inner as &dyn Fn(f32) -> f32),
        (-8.3, 7.3, 0.207, &outer),
        (-8.3, 2.55, 0.241, &left),
        (-8.3, 7.3, 0.26, &adjacent),
        (-8.3, 7.3, 0.31, &far),
        (-8.3, 7.3, 0.24, &far_edge),
    ] {
        plot.path(
            Pen {
                diameter,
                flow: diameter * 212.,
                ..outline
            },
            (0..=160).map(|k| {
                let y = y0 + (y1 - y0) * k as f32 / 160.;
                point(
                    f(y) + 0.036 * (y * 4.7 + f(y)).sin() + 0.014 * (y * 13.3).cos(),
                    y,
                )
            }),
            33.,
        );
    }
    for line in [&inner as &dyn Fn(f32) -> f32, &left] {
        plot.path(
            Pen {
                diameter: 0.184,
                flow: 27.,
                ..outline
            },
            (0..=80).map(|k| {
                let y = 2.5 + 4.8 * k as f32 / 80.;
                point(line(y) + 0.03 * (y * 5.2).sin(), y)
            }),
            32.,
        );
    }
    // Another narrow stroke crosses the lower right band.
    plot.line(
        Pen {
            diameter: 0.18,
            flow: 32.,
            ..outline
        },
        point(far(2.3) - 0.09, 2.3),
        point(far(6.4) - 0.04, 6.4),
        32.,
    );
    // Fine overrun into the uncoloured wedge.
    plot.line(
        Pen {
            diameter: 0.14,
            flow: 22.,
            ..outline
        },
        point(-0.76, 2.49),
        point(-1.19, 3.25),
        31.,
    );
    // A second, slightly offset pass thickens the lower leg of the bend.
    plot.path(
        Pen {
            diameter: 0.225,
            flow: 47.,
            ..outline
        },
        (0..=60).map(|k| {
            let y = -0.27 + 2.43 * k as f32 / 60.;
            point(inner(y) + 0.205 + 0.045 * (y * 3.).cos(), y)
        }),
        31.,
    );
    plot.path(
        outline,
        [
            point(-14., -0.23),
            point(-5.7, -0.38),
            point(-3.45, -0.33),
            point(-3.0, -0.28),
            point(-2.45, -0.40),
            point(-1.9, -0.26),
            point(-1.1, -0.23),
            point(0.28, -0.16),
            point(1.07, -0.27),
        ]
        .into_iter(),
        32.,
    );
    plot.path(
        Pen {
            diameter: 0.245,
            flow: 54.,
            ..outline
        },
        (0..=280).map(|i| {
            let x = -14. + i as f32 * 0.1;
            point(
                x,
                baseline(x) + 0.018 * (x * 7.1).sin() + 0.011 * (x * 17.).cos(),
            )
        }),
        32.,
    );
    plot
}

// Piecewise measured X positions along the peach return. Keeping the
// inner outline open avoids inventing a join across the paper gap.
fn at(y: f32, knots: &[(f32, f32)]) -> f32 {
    let k = knots.partition_point(|p| p.0 < y).clamp(1, knots.len() - 1);
    let (a, x) = knots[k - 1];
    let (b, z) = knots[k];
    x + (z - x) * ((y - a) / (b - a)).clamp(0., 1.)
}
pub fn peach_return() -> Plot {
    let mut plot = Plot::default();
    let outer = &[
        (-7.9, 1.1),
        (-7.25, 2.63),
        (-6.75, 3.30),
        (-6.2, 3.8),
        (-5.1, 4.25),
        (-3.75, 4.79),
        (-2.8, 4.95),
        (-1.1, 4.87),
        (0.4, 4.67),
        (1.2, 4.5),
        (2.4, 4.57),
        (3.5, 4.53),
        (4.2, 4.34),
        (5.1, 3.76),
        (7.9, 1.68),
    ];
    let upper = &[
        (-4.82, -1.24),
        (-4.68, -2.14),
        (-4.22, -3.28),
        (-3.72, -4.39),
        (-2.35, -6.38),
        (-1.1, -7.67),
    ];
    let lower = &[
        (0.12, -7.6),
        (0.47, -6.56),
        (1.2, -5.02),
        (2.35, -3.42),
        (3.6, -1.34),
        (4.23, -0.53),
    ];
    let inside = &[
        (-4.82, -1.24),
        (-4.64, -0.65),
        (-4.17, -0.03),
        (-3.58, 0.63),
        (-3., 1.16),
        (-2.5, 1.43),
        (-1.74, 1.52),
        (-0.5, 1.46),
        (0.44, 1.27),
        (1.98, 0.91),
        (2.62, 0.68),
        (3.18, 0.27),
        (3.67, -0.23),
    ];
    let bottom = &[(4., -7.7), (5.4, -6.06), (7.9, -3.18)];
    let nearby = &[(2.1, 7.7), (4.2, 6.2), (5.8, 5.13), (7.9, 3.72)];
    let spill = &[
        (-5., 0.),
        (-3.6, 0.34),
        (-1.35, 0.88),
        (1.15, 0.94),
        (2.7, 0.48),
        (3.32, 0.),
    ];
    for j in 0..114 {
        let y = -7.92 + j as f32 * 0.14;
        let x0 = if y < 4. { -8. } else { at(y, bottom) };
        let x1 = at(y, outer) + at(y, spill);
        if (-4.85..3.92).contains(&y) {
            if y < -1.1 {
                hatch(&mut plot, PEACH, y, x0, at(y, upper) - 0.09);
            }
            if y > 0.12 {
                hatch(&mut plot, PEACH, y, x0, at(y, lower));
            }
            let over = 0.47 * ((y - 1.9) * 0.62).cos().max(0.);
            hatch(&mut plot, PEACH, y, at(y, inside) - over, x1);
        } else {
            hatch(&mut plot, PEACH, y, x0, x1);
        }
        if y > 2.1 {
            hatch(&mut plot, PEACH, y, at(y, nearby), 8.);
        }
    }
    for (path, d) in [
        (outer.as_slice(), 0.355),
        (upper, 0.29),
        (lower, 0.325),
        (inside, 0.325),
        (bottom, 0.32),
        (nearby, 0.20),
    ] {
        plot.path(
            Pen {
                diameter: d,
                flow: 225. * d,
                ..PENS[0]
            },
            path.iter().map(|&(y, x)| point(x, y)),
            33.,
        );
    }
    plot
}

// Controlled lines for repeatable colour and edge measurements.
pub fn swatches() -> Plot {
    let mut plot = Plot::default();
    for (pen, y) in [
        (PENS[0], 8.6),
        (marker(OLIVE), 10.6),
        (marker(PEACH), 12.8),
        (marker(ORANGE), 15.),
    ] {
        plot.line(pen, [11., y], [25., y], 32.);
    }
    plot
}

pub fn proof(dir: &Path) -> Result<(), Box<dyn std::error::Error>> {
    std::fs::create_dir_all(dir)?;
    let (d, q) = super::proof_device()?;
    let mut gpu = Engine::new(&d, &q);
    let field = |mm: f32| ([mm, mm], CENTER);
    for (name, mut plot, views) in [
        (
            "swatches",
            swatches(),
            &[field(12.), ([3., 3.], [18., 8.6])][..],
        ),
        (
            "junction",
            junction(),
            &[field(8.), field(1.86), (CROP_SIZE, CROP_CENTRE)],
        ),
        (
            "return",
            peach_return(),
            &[field(14.9), ([4., 4.], [18.145, 15.708])],
        ),
    ] {
        let mut brush = Brush::default();
        let mut enc = d.create_command_encoder(&Default::default());
        gpu.clear(&mut enc);
        q.submit([enc.finish()]);
        let mut controls = Controls {
            frame: [0, WIDTH, HEIGHT, 0],
            light: [-0.46, -0.54, 0.7, 0.],
            view: [2., 0., 0., 0.],
            ..Default::default()
        };
        while plot.pending() {
            plot.advance(|pen, a, b, dt| brush.stroke(pen, a, b, dt));
            let mut enc = d.create_command_encoder(&Default::default());
            gpu.encode(&mut enc, &q, controls, &brush.take(), 1);
            q.submit([enc.finish()]);
        }
        for _ in 0..10 {
            let mut enc = d.create_command_encoder(&Default::default());
            gpu.encode(&mut enc, &q, controls, &[], 60);
            q.submit([enc.finish()]);
        }
        for &([w, h], [x, y]) in views {
            // Keep the requested field at native pitch in the 2:1 render buffer.
            controls.camera = [x, y, 1.5 * h, 0.];
            let mut enc = d.create_command_encoder(&Default::default());
            gpu.encode(&mut enc, &q, controls, &[], 0);
            gpu.render(&mut enc);
            let rgba = gpu.read(&d, &q, enc, (WIDTH * HEIGHT * 4) as u64);
            let side = HEIGHT as usize;
            let columns = (w / h * HEIGHT as f32).round() as usize;
            let mut rgb = Vec::with_capacity(side * columns * 3);
            let offset = (WIDTH as usize - columns) / 2 * 4;
            for row in rgba.as_chunks::<{ WIDTH as usize * 4 }>().0 {
                for p in row[offset..offset + 4 * columns].as_chunks::<4>().0 {
                    rgb.extend_from_slice(&p[..3]);
                }
            }
            crate::render::save_size(&dir.join(format!("{name}-{w}mm.png")), &rgb, columns, side)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reference_blends_do_not_multiply_carrier_or_colour() {
        let mut brush = Brush::default();
        for i in [OLIVE, PEACH, ORANGE, EMERALD] {
            let pen = marker(i);
            brush.add(0, pen, 10., true);
            let dose = brush.take()[0];
            assert_eq!(dose.ink[..2], [0., 10.]);
            assert!((dose.ink[2..].iter().sum::<f32>() - 10. * pen.strength).abs() < 1e-5);
            assert_eq!(dose.ink[4..].iter().filter(|v| **v > 0.).count(), 2);
        }
    }
    #[test]
    fn studies_are_plotted_on_sheet_using_real_doses() {
        for (mut plot, expected) in [
            (junction(), OLIVE),
            (peach_return(), PEACH),
            (swatches(), ORANGE),
        ] {
            let mut ticks = 0;
            let mut inks = [false; N + 3];
            while plot.pending() {
                plot.advance(|pen, a, b, dt| {
                    assert!(dt > 0.);
                    for [x, y] in [a, b] {
                        assert!((0. ..SIZE[0]).contains(&x) && (0. ..SIZE[1]).contains(&y));
                    }
                    inks[pen.ink] = true;
                });
                ticks += 1;
                assert!(ticks < 5000);
            }
            assert!(inks[0] && inks[PEACH] && inks[expected]);
        }
    }
}
