pub(super) const W: f32 = 2656.;
const TILE: usize = 32;
const NX: usize = (W as usize).div_ceil(TILE);
const NY: usize = 119;
const ROWS: u32 = 512;

#[derive(Clone, Copy)]
pub(super) struct Piece {
    pub name: &'static str,
    size: [u32; 2],
    dpi: u32,
    source: Source,
}
#[derive(Clone, Copy)]
enum Source {
    Recipe(&'static str),
    Contracorriente(Mapping),
}
pub(super) const CONTRACORRIENTE: usize = 2;
pub(super) const PIECES: [Piece; 3] = [
    Piece {
        name: "bands",
        size: [13792, 19672],
        dpi: 2400,
        source: Source::Recipe(include_str!("bands.plot")),
    },
    Piece {
        name: "contours",
        size: [6908, 9884],
        dpi: 1200,
        source: Source::Recipe(include_str!("contours.plot")),
    },
    Piece {
        name: "contracorriente",
        size: [7086, 7086],
        dpi: 1200,
        source: Source::Contracorriente(Mapping::ORIGINAL),
    },
];
struct Mark {
    layer: u8,
    ink: u32,
    width: f32,
    points: Vec<Vec2>,
}
impl Piece {
    pub(super) fn extent(&self) -> Vec2 {
        Vec2::new(W, self.size[1] as f32 * W / self.size[0] as f32)
    }
    pub(super) fn mm(&self) -> f32 {
        self.size[0] as f32 * 25.4 / (self.dpi as f32 * W)
    }
    pub(super) fn generated(&self) -> bool {
        self.mapping().is_some()
    }
    fn mapping(&self) -> Option<Mapping> {
        match self.source {
            Source::Recipe(_) => None,
            Source::Contracorriente(map) => Some(map),
        }
    }
    pub(in crate::gpu) fn with_mapping(mut self, map: Mapping) -> Self {
        if self.generated() {
            self.source = Source::Contracorriente(map);
            self.name = map.family.slug();
        }
        self
    }
    fn marks(&self) -> Vec<Mark> {
        let paths = match self.source {
            Source::Recipe(paths) => paths,
            Source::Contracorriente(map) => return contracorriente::generate(map),
        };
        let mut marks = vec![];
        for line in paths
            .lines()
            .map(str::trim)
            .filter(|s| !s.starts_with('#') && !s.is_empty())
        {
            let mut fields = line.split_whitespace();
            let ink = u32::from_str_radix(fields.next().unwrap(), 16).unwrap();
            let width = fields.next().unwrap().parse::<f32>().unwrap();
            let mut points = vec![];
            for chain in fields {
                let smooth = chain.starts_with('~');
                let xy: Vec<Vec2> = chain
                    .trim_start_matches('~')
                    .split('/')
                    .map(|p| {
                        let (x, y) = p.split_once(',').unwrap();
                        Vec2::new(x.parse().unwrap(), y.parse().unwrap())
                    })
                    .collect();
                points.push(xy[0]);
                for i in 1..xy.len() {
                    let (a, b) = (xy[i - 1], xy[i]);
                    if smooth {
                        // Hermite interpolation with tangents limited by local chord length.
                        let d = a.distance(b);
                        let u = (b - xy[i.saturating_sub(2)]).normalize_or_zero() * d;
                        let v = (xy[(i + 1).min(xy.len() - 1)] - a).normalize_or_zero() * d;
                        let steps = (d / 14.).ceil() as usize;
                        for j in 1..steps {
                            let t = j as f32 / steps as f32;
                            points.push(
                                a.lerp(b, t * t * (3. - 2. * t))
                                    + t * (1. - t) * ((1. - t) * u - t * v),
                            );
                        }
                    }
                    points.push(b);
                }
            }
            assert!(points.len() >= 2, "{line}");
            if width == 0. {
                points.push(points[0]);
            }
            points.dedup();
            marks.push(Mark {
                layer: 0,
                ink,
                width,
                points,
            });
        }
        marks
    }
}

// A bin holds only local strokes and the edges needed for a rightward
// crossing test. Mark order is also overprint order.
#[derive(Default)]
struct Bins {
    tiles: Vec<[u32; 2]>,
    spans: Vec<[u32; 4]>,
    edges: Vec<[f32; 8]>,
    passes: Vec<[f32; 4]>,
}
impl Bins {
    fn new(marks: &[Mark]) -> Self {
        let mut bins = Self::default();
        let mut lists = vec![vec![]; NX * NY];
        for (m, motion) in marks.iter().zip(animation::schedule(marks)) {
            let base = bins.passes.len() as f32;
            if m.width == 0. {
                bins.passes.extend_from_slice(&motion.intervals);
            }
            let pad = 8. + m.width * 0.7;
            let lo = m.points.iter().copied().reduce(Vec2::min).unwrap() - pad;
            let hi = m.points.iter().copied().reduce(Vec2::max).unwrap() + pad;
            for y in lo.y as usize / TILE..=(hi.y as usize / TILE).min(NY - 1) {
                let row = (y * TILE) as f32;
                let edges: Vec<_> = m
                    .points
                    .windows(2)
                    .enumerate()
                    .filter(|(_, e)| {
                        e[0].y.max(e[1].y) >= row - pad
                            && e[0].y.min(e[1].y) <= row + TILE as f32 + pad
                    })
                    .collect();
                for x in lo.x as usize / TILE..=(hi.x as usize / TILE).min(NX - 1) {
                    let col = (x * TILE) as f32;
                    let start = bins.edges.len() as u32;
                    for &(index, e) in &edges {
                        let (a, b) = (e[0], e[1]);
                        if a.x.max(b.x) < col - pad
                            || (m.width > 0. && a.x.min(b.x) > col + TILE as f32 + pad)
                        {
                            continue;
                        }
                        let [start_t, end_t, offset, _] = if m.width == 0. {
                            [
                                motion.intervals[0][0],
                                motion.intervals.last().unwrap()[1],
                                base,
                                0.,
                            ]
                        } else {
                            motion.intervals[index]
                        };
                        bins.edges
                            .push([a.x, a.y, b.x, b.y, start_t, end_t, offset, 0.]);
                    }
                    let end = bins.edges.len() as u32;
                    if start != end {
                        lists[y * NX + x].push([start, end, m.ink, m.width.to_bits()]);
                    }
                }
            }
        }
        // A storage binding needs at least one element even for line-only prints.
        if bins.passes.is_empty() {
            bins.passes.push([0.; 4]);
        }
        for list in lists {
            let start = bins.spans.len() as u32;
            bins.spans.extend(list);
            bins.tiles.push([start, bins.spans.len() as u32]);
        }
        if bins.edges.is_empty() {
            bins.spans.push([0; 4]);
            bins.edges.push([0.; 8]);
        }
        bins
    }
}
