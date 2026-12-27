//! Paths in millimetres, Y down. Each tick can contain several short spans,
//! so sampling a curve more densely doesn't change its total ink load.
use crate::model::{DT, HAIRLINE, PENS, Pen, Point, Sheet};
use std::collections::VecDeque;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Study {
    Interference,
    Speed,
    Axioms,
    Vertical,
    Turns,
    Rewet,
    Overprint,
    Contours,
}
pub const STUDIES: [(Study, &str); 8] = [
    (Study::Interference, "Crossings"),
    (Study::Speed, "Speed test"),
    (Study::Turns, "Corner dwell"),
    (Study::Rewet, "Rewet"),
    (Study::Axioms, "Axioms"),
    (Study::Vertical, "Pinsky"),
    (Study::Overprint, "Overprint"),
    (Study::Contours, "Contours"),
];

struct Move {
    a: Point,
    b: Point,
    pen: Pen,
    seconds: f32,
}
#[derive(Default)]
pub struct Plot(VecDeque<Move>);

impl Plot {
    pub(crate) fn line(&mut self, pen: Pen, a: Point, b: Point, speed: f32) {
        let seconds = (a[0] - b[0]).hypot(a[1] - b[1]) / speed;
        if seconds > 1e-7 {
            self.0.push_back(Move { a, b, pen, seconds });
        }
    }
    pub(crate) fn path(&mut self, pen: Pen, points: impl Iterator<Item = Point>, speed: f32) {
        let mut prev = None;
        for p in points {
            if let Some(q) = prev {
                self.line(pen, q, p, speed);
            }
            prev = Some(p);
        }
    }
    pub fn pending(&self) -> bool {
        !self.0.is_empty()
    }
    pub fn step(&mut self, sheet: &mut Sheet) {
        self.advance(|pen, a, b, dt| sheet.stroke(pen, a, b, dt));
        sheet.tick();
    }
    pub fn advance(&mut self, mut deposit: impl FnMut(Pen, Point, Point, f32)) {
        let mut left = DT;
        while let Some(span) = self.0.front_mut() {
            let dt = span.seconds.min(left);
            let t = dt / span.seconds;
            let end = std::array::from_fn(|k| span.a[k] + (span.b[k] - span.a[k]) * t);
            if span.pen.flow > 0. {
                deposit(span.pen, span.a, end, dt);
            }
            span.a = end;
            span.seconds -= dt;
            left -= dt;
            if span.seconds <= 0. {
                self.0.pop_front();
            }
            if left <= 0. {
                break;
            }
        }
    }
    pub fn new(study: Study, pen: Pen, speed: f32) -> Self {
        let mut plot = Self::default();
        match study {
            Study::Contours => {
                // Three translucent sweeps crossed by offset carbon contours.
                let curve = |t: f32, u: f32| {
                    let (y, x) = t.sin_cos();
                    let wave = (3. * t + u * 2.4).sin();
                    [
                        9. + (7.45 - 3.2 * u) * x + 0.78 * wave,
                        6. + (3.4 - 1.9 * u) * y + 1.32 * (2. * t - u * 1.6).sin() - 0.6 * x,
                    ]
                };
                for (ink, a, b) in [(3, 0.07, 2.45), (4, 2.35, 4.85), (5, 4.74, 6.65)] {
                    let pen = Pen {
                        ink,
                        diameter: 1.95,
                        angle: 78.,
                        flow: 370.,
                        ..PENS[2]
                    };
                    plot.path(
                        pen,
                        (0..=96).map(|j| curve(a + (b - a) * j as f32 / 96., 0.38)),
                        28.,
                    );
                }
                for k in 0..12 {
                    let pen = Pen {
                        diameter: 0.09,
                        flow: 10.,
                        ..HAIRLINE
                    };
                    plot.path(
                        pen,
                        (0..=240).map(|j| {
                            curve(std::f32::consts::TAU * j as f32 / 240., k as f32 / 11.)
                        }),
                        39.,
                    );
                }
            }
            Study::Overprint => {
                // Three controlled passes based on the colour intersections in
                // Grid Deformations. Keep the dry ground between bands visible.
                let marker = Pen {
                    angle: 90.,
                    flow: 465.,
                    diameter: 1.45,
                    ..PENS[2]
                };
                plot.line(Pen { ink: 4, ..marker }, [2., 3.6], [16., 3.6], 25.);
                plot.line(Pen { ink: 5, ..marker }, [2., 8.4], [16., 8.4], 25.);
                plot.path(
                    Pen {
                        ink: 3,
                        angle: 0.,
                        ..marker
                    },
                    [[5., 1.], [6.8, 6.], [12., 6.], [13.8, 11.]].into_iter(),
                    25.,
                );
                for i in 0..4 {
                    let inset = i as f32 * 0.39;
                    let pen = if i == 0 {
                        Pen {
                            diameter: 0.16,
                            flow: 27.,
                            ..PENS[0]
                        }
                    } else {
                        HAIRLINE
                    };
                    plot.path(
                        pen,
                        [
                            [3. + inset, 5.8],
                            [9., 1.5 + inset],
                            [15. - inset, 5.8],
                            [9., 10.5 - inset],
                            [3. + inset, 5.8],
                        ]
                        .into_iter(),
                        32.,
                    );
                }
            }
            Study::Interference => {
                let orange = Pen {
                    diameter: 2.15,
                    angle: 14.,
                    ..PENS[2]
                };
                plot.path(
                    orange,
                    (0..=240).map(|i| {
                        let a = i as f32 / 240. * 5.25 - 1.18;
                        [9.3 + 4.95 * a.cos() + 1.8 * a.sin(), 6.05 + 3.95 * a.sin()]
                    }),
                    23.,
                );
                for j in 0..7 {
                    let k = j as f32;
                    plot.path(
                        Pen {
                            diameter: 0.19,
                            flow: 36.,
                            ..PENS[0]
                        },
                        (0..=160).map(|i| {
                            let t = i as f32 / 160.;
                            [
                                1.45 + 15.05 * t,
                                6.5 - 2.6 * (t * 6.8 - 0.32 + k * 0.14).sin() + 0.45 * k - 3.85 * t,
                            ]
                        }),
                        32.,
                    );
                }
                plot.path(
                    Pen {
                        diameter: 0.68,
                        flow: 225.,
                        ..PENS[1]
                    },
                    (0..=240).map(|i| {
                        let a = i as f32 / 240. * 5.82 - 2.;
                        [7.6 + 4.3 * a.cos() - 1.38 * a.sin(), 6.2 + 4.34 * a.sin()]
                    }),
                    19.,
                );
            }
            Study::Speed => {
                for (row, p) in PENS.into_iter().enumerate() {
                    for (col, v) in [10., 25., 50.].into_iter().enumerate() {
                        let x = 1.60 + 5.55 * col as f32;
                        let y = 2. + 4. * row as f32;
                        plot.line(p, [x, y], [x + 3.6, y], v);
                    }
                }
            }
            Study::Turns => {
                for (row, p) in PENS.into_iter().enumerate() {
                    let y = 1.15 + 4. * row as f32;
                    for (col, seconds) in [0., 0.06, 0.24].into_iter().enumerate() {
                        let x = 1.6 + 5.65 * col as f32;
                        let turn = [x + 3.1, y];
                        plot.line(p, [x, y], turn, 25.);
                        if seconds > 0. {
                            plot.0.push_back(Move {
                                a: turn,
                                b: turn,
                                pen: p,
                                seconds,
                            });
                        }
                        plot.line(p, turn, [turn[0], y + 1.85], 25.);
                    }
                }
            }
            Study::Rewet => {
                // Three identical lines per ink. Keep one reference and
                // sweep clear carriers across the other two after 5 s.
                for (row, p) in PENS.into_iter().enumerate() {
                    let y = 2. + 4. * row as f32;
                    for x in [1.3, 6.95, 12.6] {
                        plot.line(p, [x, y], [x + 4., y], 25.);
                    }
                }
                plot.0.push_back(Move {
                    a: [0.; 2],
                    b: [0.; 2],
                    pen: Pen { flow: 0., ..pen },
                    seconds: 5.,
                });
                for (x, ink) in [(8.95, 1), (14.6, 2)] {
                    let clear = Pen {
                        ink,
                        strength: 0.,
                        angle: 0.,
                        flow: 830.,
                        ..PENS[2]
                    };
                    plot.line(clear, [x, 0.5], [x, 11.5], 13.);
                }
            }
            Study::Axioms => {
                // The archived sample is one G21 G90 polyline with Z0 down.
                // Clip each G1 at true scale, retaining column transitions.
                let data = include_str!("../../axioms/plot_example.gcode");
                let mut prev = None;
                for line in data
                    .lines()
                    .filter(|l| l.starts_with("G1 X") && l.contains(" F"))
                {
                    let mut words = line.split_whitespace().skip(1);
                    let mut number = || words.next().unwrap()[1..].parse::<f32>().unwrap();
                    let q = [number() - 113., 136. - number()];
                    if let Some(p) = prev
                        && let Some((a, b)) = clip(p, q)
                    {
                        plot.line(pen, a, b, speed);
                    }
                    prev = Some(q);
                }
            }
            Study::Vertical => {
                let word =
                    pinsky_vertical::layout("PINSKY", pinsky_vertical::Cut::Regular, 0).unwrap();
                for bar in word.strokes {
                    let nib = if bar.accent {
                        Pen {
                            ink: 2,
                            flow: pen.flow * 1.9,
                            angle: 90.,
                            ..pen
                        }
                    } else {
                        pen
                    };
                    plot.path(
                        nib,
                        bar.axis(80, |x, y| {
                            let [a, b, _] = pinsky_vertical::exponential(x, y, 1.15);
                            [9. + 5.36 * b, 8.44 - 5.36 * a]
                        })
                        .into_iter(),
                        speed,
                    );
                }
            }
        }
        // Preserve archived speeds and 1:1 millimetres on the larger stock.
        for span in &mut plot.0 {
            for p in [&mut span.a, &mut span.b] {
                p[0] += 9.;
                p[1] += 6.;
            }
        }
        plot
    }
}

fn clip(a: Point, b: Point) -> Option<(Point, Point)> {
    let (mut lo, mut hi) = (0f32, 1f32);
    for (k, size) in [18., 12.].into_iter().enumerate() {
        let d = b[k] - a[k];
        if d.abs() < 1e-8 {
            if !(0.0..=size).contains(&a[k]) {
                return None;
            }
        } else {
            let t0 = -a[k] / d;
            let t1 = (size - a[k]) / d;
            lo = lo.max(t0.min(t1));
            hi = hi.min(t0.max(t1));
        }
    }
    let at = |t| std::array::from_fn(|k| a[k] + t * (b[k] - a[k]));
    (lo < hi).then(|| (at(lo), at(hi)))
}
