//! The exposed fraction of the paper. Graph inventories are pL.
//! Grid film, graph and upper pores exchange measured amounts each tick.
use crate::{model::*, paper::Paper};
use glam::Vec3;
use std::ops::{Index, IndexMut};
pub const NONE: u32 = u32::MAX;
pub const PITCH: f32 = 0.015;

pub fn index([x, y]: Point) -> usize {
    ((y / DX) as usize).min(H - 1) * W + ((x / DX) as usize).min(W - 1)
}
fn distance2(a: Point, b: Point) -> f32 {
    (a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)
}

// Cell ranges in a single packed array, including empty cells.
pub struct Bins {
    starts: Vec<u32>,
    ids: Vec<u32>,
}
impl Index<usize> for Bins {
    type Output = [u32];
    fn index(&self, i: usize) -> &[u32] {
        &self.ids[self.starts[i] as usize..self.starts[i + 1] as usize]
    }
}
impl Bins {
    fn new(nodes: &[Node]) -> Self {
        let mut starts = vec![0; W * H + 1];
        for n in nodes {
            starts[index(n.pos) + 1] += 1;
        }
        for i in 1..starts.len() {
            starts[i] += starts[i - 1];
        }
        let mut next = starts.clone();
        let mut ids = vec![0; nodes.len()];
        for (i, n) in nodes.iter().enumerate() {
            let k = &mut next[index(n.pos)];
            ids[*k as usize] = i as u32;
            *k += 1;
        }
        Self { starts, ids }
    }
}

// Untouched sites share an immutable zero. A wet or stained site keeps
// its slot after drying so rewetting sees the original bound pigment.
pub struct States {
    slots: Vec<u32>,
    values: Vec<State>,
}
impl States {
    fn new(n: usize) -> Self {
        Self {
            slots: vec![0; n],
            values: vec![State::default()],
        }
    }
    fn clear(&mut self) {
        self.slots.fill(0);
        self.values.truncate(1);
    }
    pub fn iter(&self) -> impl Iterator<Item = &State> {
        self.slots.iter().map(|&slot| &self.values[slot as usize])
    }
    pub fn allocated(&self) -> usize {
        self.values.len() - 1
    }
}
impl Index<usize> for States {
    type Output = State;
    fn index(&self, i: usize) -> &State {
        &self.values[self.slots[i] as usize]
    }
}
impl IndexMut<usize> for States {
    fn index_mut(&mut self, i: usize) -> &mut State {
        if self.slots[i] == 0 {
            self.slots[i] = self.values.len() as u32;
            self.values.push(State::default());
        }
        &mut self.values[self.slots[i] as usize]
    }
}

pub struct Node {
    pub pos: Point,
    pub strand: u32,
    pub z: f32,          // mm above the upper pore plane
    pub diameter: f32,   // µm
    pub capacity: f32,   // nominal mobile volume, pL
    pub links: [u32; 3], // arclength -, + and a possible inter-fibre contact
}
impl Node {
    pub fn xyz(&self) -> Vec3 {
        Vec3::new(self.pos[0], self.pos[1], self.z)
    }
    // Squared arclength correction keeps the axial CFL bound even on
    // steep sections. Contact resistance also grows with separation.
    fn conductance(&self, b: &Node, contact: bool) -> f32 {
        let length2 = self.xyz().distance_squared(b.xyz());
        if contact {
            0.31 / (1. + length2 / (PITCH * PITCH))
        } else {
            (PITCH * PITCH / length2.max(PITCH * PITCH)).min(1.)
        }
    }
}
#[derive(Clone, Copy, Default)]
pub struct State {
    pub film: Fluid,
    pub wall: f32,
    pub fixed: [f32; N],
    pub arrival: Option<u32>,
}
#[derive(Clone, Copy, Default)]
struct Change {
    film: Fluid,
    wall: f32,
}

pub struct Transfer {
    pub from: u32,
    pub to: u32,
    pub pl: f32,
    pub bridge: bool,
}

// Passive Lagrangian samples of the surface solvent. A particle chooses
// at most one edge per tick, before the active list is compacted. Its
// transition probabilities are exactly the outgoing volume fractions.
#[derive(Clone, Copy)]
pub struct Particle {
    pub from: u32,
    pub at: u32,
    random: u32,
}
impl Particle {
    fn draw(&mut self) -> f32 {
        self.random ^= self.random << 13;
        self.random ^= self.random >> 17;
        self.random ^= self.random << 5;
        (self.random >> 8) as f32 / 16777216.
    }
}
#[derive(Default)]
pub struct Tracers {
    pub enabled: bool,
    pub particles: Vec<Particle>,
    routes: Vec<[f32; 3]>,
    serial: u32,
}
impl Tracers {
    const LIMIT: usize = 65536;
    fn seed(&mut self, id: usize, pl: f32) {
        if !self.enabled || pl <= 0. || self.particles.len() >= Self::LIMIT {
            return;
        }
        self.serial = self.serial.wrapping_add(1);
        let mut particle = Particle {
            from: id as u32,
            at: id as u32,
            random: self.serial.wrapping_mul(0x9e3779b9) | 1,
        };
        // Stochastic rounding gives small film transfers a chance to show.
        let n = ((pl * 2. + particle.draw()) as usize).min(Self::LIMIT - self.particles.len());
        for _ in 0..n {
            self.serial = self.serial.wrapping_add(1);
            particle.random = self.serial.wrapping_mul(0x85ebca6b) | 1;
            self.particles.push(particle);
        }
    }
    fn step(&mut self, nodes: &[Node], slots: &[u32]) {
        for particle in &mut self.particles {
            let i = particle.at as usize;
            particle.from = particle.at;
            let mut u = particle.draw();
            for (edge, &p) in self.routes[slots[i] as usize - 1].iter().enumerate() {
                if u < p {
                    particle.at = nodes[i].links[edge];
                    break;
                }
                u -= p;
            }
        }
    }
}

pub struct Network {
    pub transfers: Vec<Transfer>,
    pub tracers: Tracers,
    pub nodes: Vec<Node>,
    pub state: States,
    pub bins: Bins,
    delta: Vec<Change>,
    active: Vec<u32>,
    slot: Vec<u32>,
    touched: Vec<bool>,
    pub evaporated: [f64; 2],
    pub arrivals: usize,
    pub bridges: usize,
}
impl Network {
    pub fn new(paper: &Paper) -> Self {
        let mut nodes = Vec::with_capacity(paper.strands.iter().map(|s| s.points.len()).sum());
        for (strand, fibre) in paper.strands.iter().enumerate() {
            if fibre.points.len() < 2 {
                continue;
            }
            let level = (fibre.elevation - 0.015) / 0.258;
            let phase = (strand as f32 * 2.39996).sin();
            for (k, &pos) in fibre.points.iter().enumerate() {
                let id = nodes.len() as u32;
                let twist = 0.5 + 0.5 * (phase * 7. + k as f32 * 0.32).sin();
                let diameter = 14.0 + 2.6 * phase + 5.0 * twist;
                // Undulation through a roughly 65 µm surface layer.
                let z = 0.009
                    + 0.049 * level
                    + 0.005 * (k as f32 * 0.37 + phase * 4.).sin()
                    + 0.003 * twist;
                let prev = if k > 0 { id - 1 } else { NONE };
                let next = if k + 1 < fibre.points.len() {
                    id + 1
                } else {
                    NONE
                };
                nodes.push(Node {
                    pos,
                    strand: strand as u32,
                    z,
                    diameter,
                    capacity: diameter * 0.085,
                    links: [prev, next, NONE],
                });
            }
        }
        let mut bins = Bins::new(&nodes);
        // Geometrical crossings alone do not imply hydraulic contact.
        // Pair nearby, similarly elevated samples, at most once per sample.
        let mut bridges = 0;
        for i in 0..nodes.len() {
            if nodes[i].links[2] != NONE {
                continue;
            }
            let a = &nodes[i];
            let mut best = f32::MAX;
            let mut pair = None;
            for cell in neighbours(index(a.pos), 1) {
                for &j in &bins[cell] {
                    if j as usize <= i {
                        continue;
                    }
                    let b = &nodes[j as usize];
                    if a.strand == b.strand || b.links[2] != NONE {
                        continue;
                    }
                    let d = a.xyz().distance_squared(b.xyz());
                    if d < best && d < ((a.diameter + b.diameter) * 0.00042).powi(2) {
                        best = d;
                        pair = Some(j);
                    }
                }
            }
            if let Some(j) = pair {
                nodes[i].links[2] = j;
                nodes[j as usize].links[2] = i as u32;
                bridges += 1;
            }
        }
        // Rank the exposed samples by elevation for nib contact.
        for bounds in bins.starts.windows(2) {
            let bin = &mut bins.ids[bounds[0] as usize..bounds[1] as usize];
            bin.sort_unstable_by(|&a, &b| nodes[b as usize].z.total_cmp(&nodes[a as usize].z));
        }
        let n = nodes.len();
        Self {
            transfers: Vec::new(),
            tracers: Tracers::default(),
            nodes,
            bins,
            state: States::new(n),
            delta: vec![],
            active: vec![],
            slot: vec![0; n],
            touched: vec![false; W * H],
            evaporated: [0.; 2],
            arrivals: 0,
            bridges,
        }
    }
    pub fn clear(&mut self) {
        self.transfers.clear();
        self.tracers = Tracers {
            enabled: self.tracers.enabled,
            ..Tracers::default()
        };
        self.state.clear();
        self.active.clear();
        self.slot.fill(0);
        self.delta.clear();
        self.touched.fill(false);
        self.evaporated = [0.; 2];
        self.arrivals = 0;
    }
    pub fn track(&mut self, enable: bool) {
        if enable == self.tracers.enabled {
            return;
        }
        self.tracers.enabled = enable;
        self.tracers.particles.clear();
        if enable {
            for &id in &self.active {
                self.tracers
                    .seed(id as usize, self.state[id as usize].film.volume());
            }
        }
    }
    pub fn active_count(&self) -> usize {
        self.active.len()
    }
    pub fn wet(&self) -> bool {
        !self.active.is_empty()
    }
    pub fn nearest(&self, p: Point) -> usize {
        let mut best = f32::MAX;
        let mut id = 0;
        for r in [1, 4, 16, 64, W] {
            for i in neighbours(index(p), r) {
                for &j in &self.bins[i] {
                    let node = &self.nodes[j as usize];
                    let d = distance2(p, node.pos);
                    if d < best {
                        best = d;
                        id = j as usize;
                    }
                }
            }
            if best < (r as f32 * DX).powi(2) {
                break;
            }
        }
        id
    }
    fn wake(&mut self, i: usize) {
        if self.slot[i] == 0 {
            self.slot[i] = 1 + self.active.len() as u32;
            self.delta.push(Change::default());
            self.touched[index(self.nodes[i].pos)] = true;
            self.active.push(i as u32);
        }
    }
    pub fn pulse(&mut self, i: usize, pen: Pen, pl: f32) {
        self.tracers.seed(i, pl);
        self.state[i].film.dose(pen, pl);
        self.wake(i);
    }
    pub fn project(&self, i: usize, cell: &mut Cell) {
        if !self.touched[i] {
            return;
        }
        for &id in &self.bins[i] {
            let s = self.state[id as usize];
            cell.film.add(s.film.scaled(1. / PL_PER_UM));
            cell.bound += s.wall / PL_PER_UM;
            for k in 0..N {
                cell.fixed[k] += s.fixed[k] / PL_PER_UM;
            }
        }
    }

    // Direct contact transfers unfiltered ink. Capillary exchange with
    // the pores filters mobile colour in either direction. An empty bin
    // retains its film on the grid, avoiding jumps to unrelated strands.
    pub fn feed(&mut self, i: usize, c: &mut Cell, p: Stock, site: crate::paper::Site) {
        // Contact a small patch of the exposed surface. The samples
        // closest to the nib receive more film, in proportion to d*z².
        let count = self.bins[i].len().min(3);
        if count == 0 {
            return;
        }
        let weight = |n: &Node| n.diameter * n.z * n.z;
        let film = c.film;
        let v = film.volume();
        let rate = if v > 0.001 {
            let sum: f32 = self.bins[i][..count]
                .iter()
                .map(|&id| weight(&self.nodes[id as usize]))
                .sum();
            let wet = 1. - 0.6 * p.sizing * (1. - film.fraction());
            DT * 52. * wet * v / sum
        } else {
            0.
        };
        let top = p.capacities(site)[0];
        for k in 0..count {
            let j = self.bins[i][k] as usize;
            let cap = self.nodes[j].capacity;
            let mut incoming = Fluid::default();
            let q = (rate * weight(&self.nodes[j]))
                .min((2.4 * cap - self.state[j].film.volume()).max(0.) / PL_PER_UM);
            if q > 1e-5 {
                c.film.transfer(&mut incoming, film, q, false);
            }
            let pore = c.pores;
            let head = pore.volume() / top
                - (self.state[j].film.volume() + incoming.volume() * PL_PER_UM) / cap;
            if head > 0.02 {
                let q = DT * 6. * site.openness * cap * (head - 0.02) / PL_PER_UM;
                c.pores.transfer(&mut incoming, pore, q, true);
            }
            if incoming.volume() > 0. {
                self.tracers.seed(j, incoming.volume() * PL_PER_UM);
                self.state[j].film.add(incoming.scaled(PL_PER_UM));
                self.wake(j);
            }
        }
    }
    pub fn drain(
        &mut self,
        cells: &mut [Cell],
        p: Stock,
        paper: &Paper,
        mut wake: impl FnMut(usize),
    ) {
        for &id in &self.active {
            let j = id as usize;
            let src = self.state[j].film;
            if src.volume() < 0.0005 {
                continue;
            }
            let node = &self.nodes[j];
            let i = index(node.pos);
            let site = paper.cells[i];
            let cap = p.capacities(site)[0];
            let dst = &mut cells[i].pores;
            let head = src.volume() - node.capacity * dst.volume() / cap;
            let q = (DT * 6. * site.openness * head).min((cap - dst.volume()) * PL_PER_UM);
            if q > 1e-5 {
                let mut out = Fluid::default();
                self.state[j].film.transfer(&mut out, src, q, true);
                if self.tracers.enabled {
                    self.tracers.routes[self.slot[j] as usize - 1][0] =
                        self.state[j].film.volume() / src.volume();
                }
                dst.add(out.scaled(1. / PL_PER_UM));
                wake(i);
            }
        }
        if self.tracers.enabled {
            self.tracers.particles.retain_mut(|p| {
                p.draw() < self.tracers.routes[self.slot[p.at as usize] as usize - 1][0]
            });
        }
    }
    pub fn tick(&mut self, p: Stock, ticks: u64, changes: &mut Changes) {
        self.transfers.clear();
        if self.tracers.enabled {
            self.tracers.routes.clear();
            self.tracers.routes.resize(self.active.len(), [0.; 3]);
        }
        // Explicit graph finite volumes. Both solvent and mobile colour
        // ride the outward flux. Bound water moves only within one wall.
        for k in 0..self.active.len() {
            let i = self.active[k] as usize;
            let a = self.state[i];
            let v = a.film.volume();
            let cap = self.nodes[i].capacity;
            let s = v / cap;
            let alc = a.film.alcohol / v.max(1e-10);
            let wetting = 1. - 0.65 * p.sizing * (1. - 0.86 * alc);
            let d = (0.011 + 0.006 * alc) * wetting * (0.39 + 0.61 * s.min(1.));
            let alpha = (d * DT / PITCH.powi(2)).min(0.36);
            for (edge, id) in self.nodes[i].links.into_iter().enumerate() {
                if id == NONE {
                    continue;
                }
                let j = id as usize;
                let b = self.state[j];
                let other = self.nodes[j].capacity;
                let scale = cap.min(other);
                let ds = s - b.film.volume() / other;
                let conductance = self.nodes[i].conductance(&self.nodes[j], edge == 2);
                let q = alpha * scale * ds.max(0.) * conductance;
                let w = if edge == 2 {
                    0.
                } else {
                    0.026 * conductance * scale * (a.wall / cap - b.wall / other).max(0.)
                };
                if q < 1e-6 && w < 1e-6 {
                    continue;
                }
                self.wake(j);
                let [from, to] = self
                    .delta
                    .get_disjoint_mut([k, self.slot[j] as usize - 1])
                    .unwrap();
                if q >= 1e-6 {
                    from.film.transfer(&mut to.film, a.film, q, true);
                    if self.tracers.enabled {
                        self.tracers.routes[k][edge] = q / v;
                    }
                    if q >= 0.00025 {
                        self.transfers.push(Transfer {
                            from: i as u32,
                            to: id,
                            pl: q,
                            bridge: edge == 2,
                        });
                    }
                }
                from.wall -= w;
                to.wall += w;
            }
        }
        if self.tracers.enabled {
            self.tracers.step(&self.nodes, &self.slot);
            // Reuse the route buffer for survival after uptake and evaporation.
            self.tracers.routes.resize(self.active.len(), [0.; 3]);
        }
        let mut live = 0;
        for k in 0..self.active.len() {
            let i = self.active[k] as usize;
            changes.touch(index(self.nodes[i].pos));
            let s = &mut self.state[i];
            let delta = std::mem::take(&mut self.delta[k]);
            s.film.add(delta.film);
            s.wall += delta.wall;
            let cap = self.nodes[i].capacity;
            let v = s.film.volume();
            if v > 0. {
                if s.arrival.is_none() && v > 0.015 * cap {
                    s.arrival = Some(ticks as u32 + 1);
                    self.arrivals += 1;
                }
                let alc = s.film.alcohol / v;
                let uptake = (s.film.water * DT * 1.4) * (1. - s.wall / (0.52 * cap)).max(0.);
                s.film.water -= uptake;
                s.wall += uptake;
                for (m, c) in s.film.color.iter_mut().enumerate() {
                    let off = release(m, alc) * (v / cap).min(1.);
                    let bind = DT * (FIX_RATE[m] * *c - off * s.fixed[m]);
                    *c -= bind;
                    s.fixed[m] += bind;
                }
                evaporate(
                    &mut s.film.water,
                    DT * cap * 0.26 * (1. - p.humidity) * (1. - alc),
                    &mut self.evaporated[0],
                );
                evaporate(
                    &mut s.film.alcohol,
                    DT * cap * 0.55 * alc,
                    &mut self.evaporated[1],
                );
                if s.film.volume() == 0. {
                    for m in 0..N {
                        s.fixed[m] += std::mem::take(&mut s.film.color[m]);
                    }
                }
            }
            evaporate(
                &mut s.wall,
                DT * cap * 0.047 * (1. - p.humidity),
                &mut self.evaporated[0],
            );
            if s.film.volume() + s.wall > 0. {
                self.active[live] = i as u32;
                self.slot[i] = live as u32 + 1;
                if self.tracers.enabled {
                    self.tracers.routes[live][0] = s.film.volume() / v.max(1e-9);
                }
                live += 1;
            } else {
                self.slot[i] = 0;
            }
        }
        if self.tracers.enabled {
            self.tracers.particles.retain_mut(|p| {
                let slot = self.slot[p.at as usize];
                slot > 0 && p.draw() < self.tracers.routes[slot as usize - 1][0]
            });
            for route in &mut self.tracers.routes[..live] {
                route[0] = 1.;
            }
        }
        self.active.truncate(live);
        self.delta.truncate(live);
    }
}

fn neighbours(i: usize, r: usize) -> impl Iterator<Item = usize> {
    let (x, y) = (i % W, i / W);
    (y.saturating_sub(r)..=(y + r).min(H - 1))
        .flat_map(move |v| (x.saturating_sub(r)..=(x + r).min(W - 1)).map(move |u| v * W + u))
}
fn evaporate(h: &mut f32, loss: f32, sum: &mut f64) {
    let before = *h;
    *h = (*h - loss).max(0.);
    *sum += (before - *h) as f64;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paper::Strand;

    // Two coplanar ribbons meet at their centres. A third projects onto
    // the same crossing, but sits above it without touching either.
    fn crossing() -> Network {
        let strand = |vertical: bool, z: f32| Strand {
            points: (-4..=4)
                .map(|n| {
                    let a = 0.3 + PITCH * n as f32;
                    if vertical { [0.3, a] } else { [a, 0.3] }
                })
                .collect(),
            elevation: z,
        };
        Network::new(&Paper {
            cells: vec![],
            relief: vec![],
            strands: vec![strand(false, 0.09), strand(true, 0.09), strand(false, 0.27)],
        })
    }

    #[test]
    fn ink_follows_arclength_then_contacts_without_jumping_a_gap() {
        let mut n = crossing();
        assert!(n.bridges > 0);
        n.pulse(1, PENS[1], 32.);
        n.tick(Stock::default(), 0, &mut Changes::default());
        assert!(n.state[2].film.color[1] > 0.);
        assert_eq!(n.state[4].film.volume(), 0.);
        assert!(n.state.iter().skip(9).all(|s| s.film.volume() == 0.));
        for t in 1..50 {
            n.tick(Stock::default(), t, &mut Changes::default());
        }
        assert!(n.state[13].film.color[1] > 0.);
        assert!(n.state[13].wall > 0.);
        assert!(
            n.state
                .iter()
                .skip(18)
                .all(|s| s.arrival.is_none() && s.wall == 0. && s.film.volume() == 0.)
        );
        assert!(n.state[2].arrival < n.state[13].arrival);
    }

    #[test]
    fn axial_rise_reduces_flux_at_equal_projected_length() {
        let mut n = crossing();
        let a = &n.nodes[1];
        let b = &n.nodes[2];
        let flat = a.conductance(b, false);
        n.nodes[2].z += 0.012;
        assert!(n.nodes[1].conductance(&n.nodes[2], false) < flat);
    }
    #[test]
    fn particles_follow_connected_edges_without_changing_ink() {
        let mut n = crossing();
        let mut control = crossing();
        n.track(true);
        n.pulse(1, PENS[1], 32.);
        control.pulse(1, PENS[1], 32.);
        let mut moved = false;
        for step in 0..40 {
            for graph in [&mut n, &mut control] {
                graph.tick(Stock::default(), step, &mut Changes::default());
            }
            for p in &n.tracers.particles {
                if p.from != p.at {
                    moved = true;
                    assert!(n.nodes[p.from as usize].links.contains(&p.at));
                }
                assert!(p.at < 18);
            }
            for (a, b) in n.state.iter().zip(control.state.iter()) {
                assert_eq!(a.film.color, b.film.color);
                assert_eq!(a.film.volume(), b.film.volume());
            }
        }
        assert!(moved);
        n.clear();
        assert!(n.tracers.particles.is_empty());
    }
    #[test]
    fn bound_water_diffuses_within_walls_only() {
        let mut n = crossing();
        n.state[4].wall = 0.45;
        n.wake(4);
        for t in 0..16 {
            n.tick(Stock::default(), t, &mut Changes::default());
        }
        assert!(n.state[3].wall > 0.);
        assert!(n.state.iter().skip(9).all(|s| s.wall == 0.));
        assert_eq!(n.arrivals, 0);
    }

    #[test]
    fn mixed_pulses_conserve_picolitres_through_drying() {
        let mut n = crossing();
        n.pulse(1, PENS[0], 32.);
        n.pulse(12, PENS[1], 24.);
        n.pulse(4, PENS[2], 16.);
        for t in 0..24000 {
            n.tick(Stock::default(), t, &mut Changes::default());
            if t % 30 == 0 || !n.wet() {
                let mut solvent = n.evaporated;
                let mut color = [0f64; N];
                for s in n.state.iter() {
                    assert!(s.wall >= 0. && s.film.water >= 0. && s.film.alcohol >= 0.);
                    solvent[0] += (s.wall + s.film.water) as f64;
                    solvent[1] += s.film.alcohol as f64;
                    for (k, total) in color.iter_mut().enumerate() {
                        assert!(s.film.color[k] >= 0. && s.fixed[k] >= 0.);
                        *total += (s.film.color[k] + s.fixed[k]) as f64;
                    }
                }
                for (actual, expected) in solvent
                    .into_iter()
                    .chain(color)
                    .zip([56., 16., 32., 24., 16.])
                {
                    assert!((actual - expected).abs() < 0.0005, "{actual} != {expected}");
                }
            }
            if !n.wet() {
                break;
            }
        }
        assert!(!n.wet());
        n.clear();
        assert_eq!(n.arrivals, 0);
        assert!(n.state.iter().all(|s| s.fixed == [0.; N]));
    }

    #[test]
    fn alcohol_has_no_wall_uptake_and_dye_moves_beyond_pigment() {
        let mut n = crossing();
        let travel = |n: &mut Network, p: Pen| {
            n.clear();
            n.pulse(4, p, 4.);
            for t in 0..20 {
                n.tick(Stock::default(), t, &mut Changes::default());
            }
            n.state
                .iter()
                .enumerate()
                .filter(|(i, _)| *i != 4)
                .map(|(_, s)| s.fixed[p.ink] + s.film.color[p.ink])
                .sum::<f32>()
        };
        assert!(travel(&mut n, PENS[0]) < travel(&mut n, PENS[1]));
        assert!(travel(&mut n, PENS[2]) > 0.);
        assert!(n.state.iter().all(|s| s.wall == 0.));
    }
}
