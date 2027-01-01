//! Finite volumes on an 36 x 24 mm patch. All inventories are equivalent
//! depths in micrometres. One µm times one mm² is one nanolitre.
use crate::network::Network;
use crate::paper::{Paper, Site};

// Crop the browser sheet to fit mobile memory while keeping the same cell size.
pub const W: usize = if cfg!(target_arch = "wasm32") {
    480
} else {
    1200
};
pub const H: usize = if cfg!(target_arch = "wasm32") {
    320
} else {
    800
};
pub const DX: f32 = 0.03;
pub const SIZE: Point = [W as f32 * DX, H as f32 * DX];
pub const CENTER: Point = [SIZE[0] / 2., SIZE[1] / 2.];
pub const DT: f32 = 1. / 120.;
pub const AREA: f32 = DX * DX;
pub const N: usize = 6;
// 1 µm * 1 mm² = 1 nL. The graph works in pL.
pub const PL_PER_UM: f32 = AREA * 1000.;
pub type Point = [f32; 2];

#[derive(Clone, Copy, Debug)]
pub struct Stock {
    pub caliper: f32, // µm
    pub sizing: f32,
    pub humidity: f32,
    pub tooth: f32,
}
impl Default for Stock {
    fn default() -> Self {
        Self {
            caliper: 500.,
            sizing: 0.65,
            humidity: 0.5,
            tooth: 0.75,
        }
    }
}
impl Stock {
    pub fn porosity(self) -> f32 {
        1. - 300. / (1.50 * self.caliper)
    }
    pub fn capacities(self, s: Site) -> [f32; 2] {
        let void = self.caliper * self.porosity() * (0.8 + 0.2 * s.openness);
        [void * 0.10, void * 0.90]
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Pen {
    pub ink: usize,
    pub tip: usize,
    pub diameter: f32,
    pub flow: f32, // nL/s
    pub strength: f32,
    pub angle: f32,
}
pub const PENS: [Pen; 3] = [
    Pen {
        tip: 0,
        ink: 0,
        diameter: 0.30,
        flow: 68.,
        strength: 1.,
        angle: 0.,
    },
    Pen {
        tip: 1,
        ink: 1,
        diameter: 0.48,
        flow: 142.,
        strength: 1.,
        angle: 0.,
    },
    Pen {
        tip: 2,
        ink: 2,
        diameter: 1.80,
        flow: 680.,
        strength: 1.,
        angle: 32.,
    },
];
pub const NAMES: [&str; 3] = [
    "Technical · carbon",
    "Fountain · indigo",
    "Alcohol · vermilion",
];
// Pigment, water dye, then four spirit dyes. Optical coefficients
// distinguish dyes that share the same provisional transport parameters.
const MOBILITY: [f32; N] = [0.19, 0.86, 0.98, 0.98, 0.98, 0.98];
pub(crate) const FIX_RATE: [f32; N] = [9.5, 0.85, 0.28, 0.28, 0.28, 0.28];
pub(crate) fn release(k: usize, alcohol: f32) -> f32 {
    match k {
        0 => 0.,
        1 => 0.58 * (1. - alcohol),
        _ => 2.3 * alcohol,
    }
}
impl Pen {
    pub fn alcohol(self) -> bool {
        self.ink >= 2
    }
}
pub const HAIRLINE: Pen = Pen {
    diameter: 0.10,
    flow: 11.,
    ..PENS[0]
};

#[derive(Clone, Copy, Default, Debug)]
pub struct Fluid {
    pub water: f32,
    pub alcohol: f32,
    pub color: [f32; N],
}
impl Fluid {
    pub fn volume(self) -> f32 {
        self.water + self.alcohol
    }
    pub(crate) fn fraction(self) -> f32 {
        self.alcohol / self.volume().max(1e-9)
    }
    pub fn scaled(self, factor: f32) -> Self {
        Self {
            water: self.water * factor,
            alcohol: self.alcohol * factor,
            color: self.color.map(|v| v * factor),
        }
    }
    pub fn dose(&mut self, pen: Pen, q: f32) {
        if pen.alcohol() {
            self.alcohol += q;
        } else {
            self.water += q;
        }
        self.color[pen.ink] += q * pen.strength;
    }
    pub(crate) fn transfer(&mut self, other: &mut Self, source: Self, q: f32, filter: bool) {
        let f = (q / source.volume()).min(1.);
        let water = f * source.water;
        let alcohol = f * source.alcohol;
        self.water -= water;
        other.water += water;
        self.alcohol -= alcohol;
        other.alcohol += alcohol;
        for (k, m) in MOBILITY.iter().enumerate() {
            let c = source.color[k] * f * if filter { *m } else { 1. };
            self.color[k] -= c;
            other.color[k] += c;
        }
    }
    pub(crate) fn add(&mut self, rhs: Self) {
        self.water += rhs.water;
        self.alcohol += rhs.alcohol;
        for k in 0..N {
            self.color[k] += rhs.color[k];
        }
    }
}

#[derive(Clone, Copy, Default, Debug)]
pub struct Cell {
    pub film: Fluid,
    pub pores: Fluid,
    pub core: Fluid,
    pub bound: f32,
    pub fixed: [f32; N],
    pub buried: [f32; N],
}
impl Cell {
    pub fn liquid(self) -> f32 {
        self.film.volume() + self.pores.volume() + self.core.volume() + self.bound
    }
    pub fn color(self, k: usize) -> f32 {
        self.film.color[k]
            + self.pores.color[k]
            + self.core.color[k]
            + self.fixed[k]
            + self.buried[k]
    }
}
#[derive(Clone, Copy, Default)]
struct Delta {
    film: Fluid,
    pores: Fluid,
}

#[derive(Default, Clone, Copy, Debug)]
pub struct Budget {
    pub supplied: [f64; 2],
    pub evaporated: [f64; 2],
    pub ink: [f64; N],
}

// One dirty x interval per strip. Include a cell of overlap when
// rendering so the bilinear filter changes both sides of a boundary.
pub const STRIP: usize = 32;
#[derive(Clone)]
pub struct Changes(pub [(usize, usize); H.div_ceil(STRIP)]);
impl Default for Changes {
    fn default() -> Self {
        Self([(W, 0); H.div_ceil(STRIP)])
    }
}
impl Changes {
    pub fn touch(&mut self, i: usize) {
        let range = &mut self.0[i / (W * STRIP)];
        let x = i % W;
        range.0 = range.0.min(x);
        range.1 = range.1.max(x + 1);
    }
}

pub struct Sheet {
    pub changes: Changes,
    pub paper: Paper,
    pub stock: Stock,
    pub network: Option<Network>,
    pub cells: Vec<Cell>,
    pub budget: Budget,
    pub ticks: u64,
    active: Vec<usize>,
    marked: Vec<bool>,
    delta: Vec<Delta>,
}
impl Sheet {
    pub fn new(seed: u32) -> Self {
        Self {
            paper: Paper::new(seed),
            changes: Changes::default(),
            stock: Stock::default(),
            network: None,
            cells: vec![Cell::default(); W * H],
            budget: Budget::default(),
            ticks: 0,
            active: Vec::new(),
            marked: vec![false; W * H],
            delta: vec![Delta::default(); W * H],
        }
    }
    pub fn with_network(seed: u32) -> Self {
        let mut sheet = Self::new(seed);
        sheet.network = Some(Network::new(&sheet.paper));
        // All centrelines are now owned by the spatial graph.
        sheet.paper.strands = Vec::new();
        sheet
    }

    pub fn clear(&mut self) {
        if let Some(net) = self.network.as_mut() {
            net.clear();
        }
        self.cells.fill(Cell::default());
        self.changes.0.fill((0, W));
        self.budget = Budget::default();
        self.ticks = 0;
        self.marked.fill(false);
        self.active.clear();
    }
    // Projection only. This value is never fed back to the solver.
    pub fn sample(&self, i: usize) -> Cell {
        let mut c = self.cells[i];
        if let Some(net) = &self.network {
            net.project(i, &mut c);
        }
        c
    }
    pub fn drying(&self) -> bool {
        !self.active.is_empty() || self.network.as_ref().is_some_and(Network::wet)
    }
    fn wake(&mut self, i: usize) {
        if !self.marked[i] {
            self.marked[i] = true;
            self.active.push(i);
        }
    }
    // Integrate a moving footprint, including stationary dwell. Normalize
    // before clipping so a nib crossing the boundary loses its outside dose.
    pub fn stroke(&mut self, pen: Pen, a: Point, b: Point, seconds: f32) {
        let dx = b[0] - a[0];
        let dy = b[1] - a[1];
        let steps = ((dx.hypot(dy) / (DX * 0.72)).ceil() as usize).max(1);
        let (sin, cos) = pen.angle.to_radians().sin_cos();
        let rx = pen.diameter * 0.5 / DX;
        let ry = rx * [1., 0.74, 0.33][pen.tip];
        // A narrow rigid tip can bridge hollows. The loss of contact
        // reduces total feed as well as changing the footprint.
        let rigid = if pen.tip == 0 {
            (0.22 - pen.diameter).max(0.) / 0.14
        } else {
            0.
        };
        let mut samples = Vec::new();
        for step in 0..steps {
            let t = (step as f32 + 0.5) / steps as f32;
            let x = (a[0] + dx * t) / DX - 0.5;
            let y = (a[1] + dy * t) / DX - 0.5;
            let mut total = 0.;
            samples.clear();
            let span = (rx + 1.).ceil() as i32;
            for v in y.floor() as i32 - span..=y.ceil() as i32 + span {
                for u in x.floor() as i32 - span..=x.ceil() as i32 + span {
                    let (px, py) = (u as f32 - x, v as f32 - y);
                    let ax = (cos * px + sin * py) / rx;
                    let ay = (cos * py - sin * px) / ry;
                    let r = if pen.tip == 2 {
                        (ax.powi(4) + ay.powi(4)).sqrt().sqrt()
                    } else {
                        ax.hypot(ay)
                    };
                    if r > 1. + 0.55 / ry {
                        continue;
                    }
                    let inside = (0..W as i32).contains(&u) && (0..H as i32).contains(&v);
                    let i = (v as usize).wrapping_mul(W).wrapping_add(u as usize);
                    let z = if inside {
                        self.paper.cells[i].height * self.stock.tooth
                    } else {
                        0.
                    };
                    let weight = ((1. - r) * ry + 0.5 + z * 1.36).clamp(0., 1.)
                        * (1. + z * 1.18).clamp(0.18, 1.8);
                    total += weight;
                    if inside && weight > 0. {
                        let contact = (1. + rigid * (2.45 * z - 0.38)).clamp(0., 1.);
                        if contact > 0. {
                            samples.push((i, weight * contact));
                        }
                    }
                }
            }
            let dose = pen.flow * seconds / (steps as f32 * AREA * total.max(1e-8));
            for &(i, w) in &samples {
                let f = &mut self.cells[i].film;
                // A flooded contact reduces the capillary feed from the nib.
                let h = dose * w / (1. + f.volume() / 65.);
                f.dose(pen, h);
                self.record(pen, h * AREA);
                self.changes.touch(i);
                self.wake(i);
            }
        }
    }

    fn record(&mut self, pen: Pen, nl: f32) {
        self.budget.supplied[pen.alcohol() as usize] += nl as f64;
        self.budget.ink[pen.ink] += (nl * pen.strength) as f64;
    }

    pub fn microdrop(&mut self, id: usize, pen: Pen, pl: f32) {
        self.network
            .as_mut()
            .expect("microscope requires a fibre network")
            .pulse(id, pen, pl);
        self.record(pen, pl * 0.001);
        self.changes.touch(crate::network::index(
            self.network.as_ref().unwrap().nodes[id].pos,
        ));
    }

    pub fn tick(&mut self) {
        if let Some(net) = &mut self.network {
            // Split the operators in physical time, independently of view.
            for &i in &self.active {
                let c = &mut self.cells[i];
                if c.film.volume() > 0.001 || c.pores.volume() > 0.1 {
                    net.feed(i, c, self.stock, self.paper.cells[i]);
                }
            }
            let before = net.evaporated;
            net.tick(self.stock, self.ticks, &mut self.changes);
            for (k, old) in before.into_iter().enumerate() {
                self.budget.evaporated[k] += (net.evaporated[k] - old) * 0.001;
            }
            net.drain(&mut self.cells, self.stock, &self.paper, |i| {
                if !self.marked[i] {
                    self.marked[i] = true;
                    self.active.push(i);
                }
            });
        }
        self.ticks += 1;
        // Gather signed increments from an immutable time level. Only the
        // higher head sends across each face. New wet neighbours join the
        // reaction pass now and the transport pass on the next tick.
        for n in 0..self.active.len() {
            let i = self.active[n];
            let c = self.cells[i];
            let film = c.film.volume();
            let pore = c.pores.volume();
            if film < 0.002 && pore < 0.002 {
                continue;
            }
            let site = self.paper.cells[i];
            let cap = self.stock.capacities(site)[0];
            let sat = pore / cap;
            let d = diffusivity(c.pores, self.stock, sat);
            let (x, y) = ((i % W) as i32, (i / W) as i32);
            for (du, dv) in [
                (1, 0),
                (-1, 0),
                (0, 1),
                (0, -1),
                (1, 1),
                (-1, -1),
                (1, -1),
                (-1, 1),
            ] {
                let (u, v) = (x + du, y + dv);
                if !(0..W as i32).contains(&u) || !(0..H as i32).contains(&v) {
                    continue;
                }
                let j = v as usize * W + u as usize;
                let neighbour = self.paper.cells[j];
                let dst = self.cells[j];
                let diag = du * dv;
                let weight = if diag == 0 { 2. / 3. } else { 1. / 6. };
                let grad = film - dst.film.volume();
                let head = grad + 4. * self.stock.tooth * (site.height - neighbour.height);
                let qf = if film > 0.002 && head > 0. {
                    // Lubrication mobility grows with film thickness. Relief
                    // drives pooling, with contact-line pinning at small h.
                    let mobility = 0.001 + 0.13 * (film / 28.).min(1.).powi(3);
                    // Bound the head difference as well as the inventory.
                    // Thick films would otherwise alternate across the grid.
                    weight * (DT / (DX * DX) * mobility).min(0.24) * (head - 1.15).max(0.).min(film)
                } else {
                    0.
                };
                let dst_cap = self.stock.capacities(neighbour)[0];
                let ds = sat - dst.pores.volume() / dst_cap;
                let qp = if pore > 0.002 && ds > 0. {
                    let along = if diag == 0 {
                        site.axis[0] * (du * du - dv * dv) as f32
                    } else {
                        site.axis[1] * diag as f32
                    };
                    let factor = site.openness * neighbour.openness * (1. + 0.78 * along);
                    let q = d * weight * factor * DT / (DX * DX) * cap * ds;
                    q.min(cap.min(dst_cap) * ds * weight * 0.24)
                } else {
                    0.
                };
                if qf + qp < 1e-6 {
                    continue;
                }
                self.wake(j);
                let [from, to] = self.delta.get_disjoint_mut([i, j]).unwrap();
                if qf > 0. {
                    from.film.transfer(&mut to.film, c.film, qf, false);
                }
                if qp > 0. {
                    from.pores.transfer(&mut to.pores, c.pores, qp, true);
                }
            }
        }
        let mut live = 0;
        for n in 0..self.active.len() {
            let i = self.active[n];
            let c = &mut self.cells[i];
            self.changes.touch(i);
            let delta = std::mem::take(&mut self.delta[i]);
            c.film.add(delta.film);
            c.pores.add(delta.pores);
            react(c, self.stock, self.paper.cells[i], &mut self.budget);
            if c.liquid() > 0. {
                self.active[live] = i;
                live += 1;
            } else {
                self.marked[i] = false;
            }
        }
        self.active.truncate(live);
    }
}

// Reduced Richards diffusivity D = k kr |dPc/dS| / (phi mu).
// k in m², effective suction slope in Pa, viscosity in Pa s. The wetting
// factor and the regularized power law are fitting parameters.
fn diffusivity(f: Fluid, p: Stock, s: f32) -> f32 {
    let a = f.fraction();
    let mu = 0.0024 - 0.0010 * a;
    let slope = 16000. * (1. - 0.82 * p.sizing * (1. - 0.92 * a));
    let k = 4.0e-15;
    1e6 * k * slope / (p.porosity() * mu) * (0.12 + 0.88 * s)
}

fn react(c: &mut Cell, p: Stock, site: Site, b: &mut Budget) {
    let [top, deep] = p.capacities(site);
    let film = c.film.volume();
    if film > 0. {
        let source = c.film;
        let rate = site.openness * 37. * (1. - 0.91 * p.sizing * (1. - 0.94 * source.fraction()));
        let q = (film * rate * DT)
            .min(film)
            .min((top - c.pores.volume()).max(0.));
        c.film.transfer(&mut c.pores, source, q, true);
    }
    let pore = c.pores.volume();
    if pore > 0. {
        let source = c.pores;
        let gradient = pore / top - c.core.volume() / deep;
        let q = (gradient * top * DT * site.openness * (1.35 + 2.8 * source.fraction()))
            .clamp(0., pore);
        c.pores.transfer(&mut c.core, source, q, true);
    }
    // Slower uptake of water into the fibre wall, separate from pore fill.
    for f in [&mut c.pores, &mut c.core] {
        let q = (f.water * DT * 0.68 * (1. - c.bound / 42.)).clamp(0., f.water);
        f.water -= q;
        c.bound += q;
    }
    let air = 1. - p.humidity;
    for (f, depth, buried) in [
        (&mut c.film, 1., false),
        (&mut c.pores, 0.48, false),
        (&mut c.core, 0.13, true),
    ] {
        let fixed = if buried { &mut c.buried } else { &mut c.fixed };
        let volume = f.volume();
        if f.volume() <= 0. {
            continue;
        }
        let a = f.fraction();
        for (k, m) in f.color.iter_mut().enumerate() {
            let release = release(k, a);
            let exchange = DT * (FIX_RATE[k] * *m - release * fixed[k] * (volume / 8.).min(1.));
            fixed[k] += exchange;
            *m -= exchange;
        }
        evaporate(
            &mut f.water,
            DT * 3.2 * air * depth * (1. - a),
            &mut b.evaporated[0],
        );
        evaporate(&mut f.alcohol, DT * 11. * depth * a, &mut b.evaporated[1]);
        if f.volume() == 0. {
            for (k, m) in f.color.iter_mut().enumerate() {
                fixed[k] += std::mem::take(m);
            }
        }
    }
    let loss = DT * air * (0.06 + 0.32 * c.bound);
    evaporate(&mut c.bound, loss, &mut b.evaporated[0]);
}

fn evaporate(h: &mut f32, amount: f32, sum: &mut f64) {
    let lost = if *h <= amount + 0.00001 { *h } else { amount };
    let before = *h;
    *h -= lost;
    *sum += ((before - *h) * AREA) as f64;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(s: &Sheet) {
        let mut fluid = [0f64; 2];
        let mut colors = [0f64; N];
        for (i, c) in s.cells.iter().enumerate() {
            let [cap, deep] = s.stock.capacities(s.paper.cells[i]);
            assert!(c.pores.volume() <= cap + 0.0001 && c.core.volume() <= deep + 0.0001);
            for f in [c.film, c.pores, c.core] {
                assert!(f.water >= 0. && f.alcohol >= 0. && f.color.iter().all(|x| *x >= 0.));
                fluid[0] += (f.water * AREA) as f64;
                fluid[1] += (f.alcohol * AREA) as f64;
            }
            assert!(c.bound >= 0. && c.fixed.iter().chain(&c.buried).all(|x| *x >= 0.));
            fluid[0] += (c.bound * AREA) as f64;
            for (k, m) in colors.iter_mut().enumerate() {
                *m += (c.color(k) * AREA) as f64;
            }
        }
        if let Some(net) = &s.network {
            for node in net.state.iter() {
                assert!(node.wall >= 0. && node.film.water >= 0. && node.film.alcohol >= 0.);
                fluid[0] += (node.wall + node.film.water) as f64 * 0.001;
                fluid[1] += node.film.alcohol as f64 * 0.001;
                for (k, m) in colors.iter_mut().enumerate() {
                    assert!(node.fixed[k] >= 0. && node.film.color[k] >= 0.);
                    *m += (node.fixed[k] + node.film.color[k]) as f64 * 0.001;
                }
            }
        }
        let close = |a: f64, b: f64| assert!((a - b).abs() < 1e-5 * b.max(1.), "{a} vs {b}");
        for (k, v) in fluid.iter().enumerate() {
            close(v + s.budget.evaporated[k], s.budget.supplied[k]);
        }
        for (k, v) in colors.iter().enumerate() {
            close(*v, s.budget.ink[k]);
        }
    }

    #[test]
    fn wet_pores_can_feed_an_initially_dry_strand() {
        let mut s = Sheet::with_network(137);
        let net = s.network.as_ref().unwrap();
        let i = crate::network::index(net.nodes[net.nearest([3., 5.])].pos);
        let q = 0.6 * s.stock.capacities(s.paper.cells[i])[0];
        s.cells[i].pores.dose(PENS[2], q);
        s.record(PENS[2], q * AREA);
        s.wake(i);
        s.tick();
        let net = s.network.as_ref().unwrap();
        assert!(
            net.bins[i]
                .iter()
                .any(|&id| net.state[id as usize].film.color[2] > 0.)
        );
        check(&s);
    }

    #[test]
    fn coupled_doses_move_both_ways_and_balance_until_dry() {
        let mut s = Sheet::with_network(137);
        let pt = [9., 6.];
        let j = s.network.as_ref().unwrap().nearest(pt);
        s.microdrop(j, PENS[1], 32.);
        assert!(s.cells.iter().all(|c| c.liquid() == 0.));
        assert!((s.budget.supplied[0] - 0.032).abs() < 1e-7);
        s.tick();
        assert!(s.cells.iter().any(|c| c.pores.color[1] > 0.));
        check(&s);
        s.clear();
        assert_eq!(s.sample(crate::network::index(pt)).color(1), 0.);
        for ink in 0..N {
            let p = Pen { ink, ..PENS[0] };
            s.stroke(p, pt, [9.3, 6.], DT);
            s.tick();
            assert!(
                s.network
                    .as_ref()
                    .unwrap()
                    .state
                    .iter()
                    .any(|a| a.film.color[ink] > 0.)
            );
        }
        check(&s);
        for t in 0..12000 {
            if !s.drying() {
                break;
            }
            s.tick();
            if t == 60 {
                check(&s);
            }
        }
        assert!(!s.drying());
        check(&s);
        for k in 0..N {
            let projected = (0..W * H)
                .map(|i| (s.sample(i).color(k) * AREA) as f64)
                .sum::<f64>();
            assert!((projected - s.budget.ink[k]).abs() < 1e-5);
        }
    }

    #[test]
    fn mixed_blots_conserve_all_species_through_drying() {
        let mut s = Sheet::new(137);
        for p in PENS {
            for _ in 0..10 {
                s.stroke(p, [9., 6.], [9., 6.], DT);
                s.tick();
            }
            check(&s);
        }
        for _ in 0..12000 {
            if !s.drying() {
                break;
            }
            s.tick();
        }
        check(&s);
        assert!(!s.drying());
        assert!(s.cells.iter().all(|c| c.liquid() == 0.
            && c.film.color == [0.; N]
            && c.pores.color == [0.; N]
            && c.core.color == [0.; N]));
    }

    #[test]
    fn edge_contact_is_clipped_no_wrap_or_lost_inventory() {
        let mut s = Sheet::new(73);
        s.stroke(PENS[0], [0., 0.], [0., 0.], DT);
        for _ in 0..35 {
            s.tick();
        }
        check(&s);
        assert!(s.budget.ink[0] > 0. && s.budget.ink[0] < 0.4 * (DT * PENS[0].flow) as f64);
        assert!(
            s.cells
                .iter()
                .enumerate()
                .all(|(i, c)| i % W < W / 2 && i / W < H / 2 || c.color(0) == 0.)
        );
    }

    #[test]
    fn longer_contact_increases_dose_and_sizing_reduces_uptake() {
        let mut s = Sheet::new(42);
        let mut trial = |duration, sizing| {
            s.clear();
            s.stock.sizing = sizing;
            s.stroke(PENS[1], [6., 6.], [12., 6.], duration);
            for _ in 0..5 {
                s.tick();
            }
            (
                s.budget.ink[1],
                s.cells
                    .iter()
                    .map(|c| c.pores.volume() + c.core.volume())
                    .sum::<f32>(),
            )
        };
        let fast = trial(0.12, 0.8);
        let slow = trial(0.60, 0.8);
        assert!(slow.0 > 3. * fast.0);
        assert!(trial(0.12, 0.1).1 > fast.1);
    }

    #[test]
    fn humidity_slows_water_loss_and_dry_pigment_stays_fixed() {
        let mut s = Sheet::new(137);
        let mut trial = |humidity| {
            s.clear();
            s.stock.humidity = humidity;
            s.stroke(PENS[0], [3., 3.], [3., 3.], DT);
            for _ in 0..30 {
                s.tick();
            }
            s.budget.evaporated[0]
        };
        assert!(trial(0.18) > trial(0.88));
        s.stock.humidity = 0.4;
        for _ in 0..6000 {
            if s.drying() {
                s.tick();
            } else {
                break;
            }
        }
        assert!(!s.drying());
        let i = 100 * W + 100;
        let black = s.cells[i].fixed[0];
        assert!(black > 0.);
        s.stroke(PENS[2], [3., 3.], [3., 3.], 0.05);
        for _ in 0..120 {
            s.tick();
        }
        assert_eq!(s.cells[i].fixed[0], black);
        check(&s);
    }

    #[test]
    fn a_flooded_flat_film_smooths_without_overshoot() {
        let mut s = Sheet::new(137);
        s.stock.tooth = 0.;
        // Uniform saturated pores prevent infiltration during the first step.
        let i = (H / 2) * W + W / 2;
        for y in H / 2 - 2..=H / 2 + 2 {
            for x in W / 2 - 2..=W / 2 + 2 {
                let j = x + y * W;
                s.cells[j].pores.water = s.stock.capacities(s.paper.cells[j])[0];
                s.cells[j].film.water = if j == i { 80. } else { 60. };
                s.wake(j);
            }
        }
        s.tick();
        assert!(s.cells[i].film.water > 60. && s.cells[i].film.water < 80.);
        assert!(s.cells[i - 1].film.water > 60.);
    }

    #[test]
    fn clear_alcohol_remobilizes_its_dye_without_adding_colour() {
        let mut s = Sheet::new(137);
        let mut trial = |carrier| {
            s.clear();
            let i = crate::network::index([9., 6.]);
            s.cells[i].fixed[2] = 1.;
            s.budget.ink[2] = AREA as f64;
            let wash = Pen {
                ink: carrier,
                strength: 0.,
                ..PENS[2]
            };
            s.stroke(wash, [9., 6.], [9., 6.], 0.08);
            for _ in 0..40 {
                s.tick();
            }
            check(&s);
            s.cells[i].color(2)
        };
        assert_eq!(trial(1), 1.);
        assert!(trial(2) < 0.99);
    }
}
