//! Works out how to build a thing by taking it apart in thought: a part that slides away freely comes off, and the
//! manual is that film run backwards.

use crate::fit::{self, Body, Turn, Way};
use crate::load::{Part, Tri, V, add, bounds, cross, dot, faces, mul, norm, own_box, sub};
use crate::rules::{Joint, Rules};
use std::cell::{Cell, OnceCell, RefCell};
use std::collections::HashMap;

/// All parts of one shape.
#[derive(Clone, Debug)]
pub struct Kind {
    pub name: String,
    pub parts: Vec<usize>,
    /// Length, width and thickness in mm, along the part's own axes.
    pub size: [f32; 3],
    /// Share of that box that is solid: 1 for a board or a beam.
    pub full: f32,
    /// A bar or a disc: two of its sizes are its diameter.
    pub round: bool,
    /// What turns it, for screws and nuts with six sides, such as "2.5 mm hex key".
    pub tool: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Step {
    /// What is already in place.
    pub on: Vec<usize>,
    /// What is put on: groups of parts that move as one, and the way each comes off again.
    pub put: Vec<(Vec<usize>, V)>,
    /// Nothing slides together here: the parts lock into each other.
    pub tight: bool,
    /// The grid saw no way; the real surfaces have one. How each of `put` turns as it comes off.
    pub close: Option<Vec<Option<Turn>>>,
    /// The joint of the plan that this step makes.
    pub joint: Option<usize>,
    /// Of a close step, the least room at the sides in mm.
    pub play: Option<f32>,
    /// After this step the thing does not stand by itself, the way it is drawn.
    pub falls: bool,
    /// Parts put on here that no straight way leads to any more after a later step: the part and that step, from 0.
    pub shut: Vec<(usize, usize)>,
}

#[derive(Clone, Debug)]
pub struct Plan {
    pub kinds: Vec<Kind>,
    pub steps: Vec<Step>,
    pub joints: Vec<Joint>,
    /// Rules that no order could keep.
    pub broken: Vec<String>,
}

struct Shape {
    vol: f64,
    area: f64,
    /// Spread along its own axes, smallest first.
    spread: [f64; 3],
    /// Sizes of its lopsidedness, and its sign, which a mirror image has the other way round.
    lean: [f64; 4],
    size: [f32; 3],
    full: f32,
    round: bool,
}

/// Volume integrals up to the third power, about the middle of the surface.
fn shape(t: &[Tri]) -> Shape {
    let d = |a: V| a.map(|v| v as f64);
    let areas: Vec<f64> = t.iter().map(|t| { let c = d(cross(sub(t[1], t[0]), sub(t[2], t[0]))); (c[0] * c[0] + c[1] * c[1] + c[2] * c[2]).sqrt() / 2.0 }).collect();
    let area: f64 = areas.iter().sum::<f64>().max(1e-12);
    let mut mid = [0f64; 3];
    for (t, a) in t.iter().zip(&areas) {
        (0..3).for_each(|k| mid[k] += (t[0][k] as f64 + t[1][k] as f64 + t[2][k] as f64) / 3.0 * a / area);
    }
    // The surface alone is enough to tell shapes apart, and works for open ones too.
    let mut m = [[0f64; 3]; 3];
    let mut points = vec![];
    for (t, a) in t.iter().zip(&areas) {
        let c: [[f64; 3]; 3] = t.map(|v| std::array::from_fn(|k| v[k] as f64 - mid[k]));
        // Exact up to the third power on a triangle: its middle and three points around it.
        for (w, l) in [(-27.0 / 48.0, [1.0 / 3.0; 3]), (25.0 / 48.0, [0.6, 0.2, 0.2]), (25.0 / 48.0, [0.2, 0.6, 0.2]), (25.0 / 48.0, [0.2, 0.2, 0.6])] {
            let p: [f64; 3] = std::array::from_fn(|k| c[0][k] * l[0] + c[1][k] * l[1] + c[2][k] * l[2]);
            let w = w * a / area;
            (0..9).for_each(|i| m[i / 3][i % 3] += w * p[i / 3] * p[i % 3]);
            points.push((w, p));
        }
    }
    let vol = t.iter().map(|t| { let q = t.map(|v| [v[0] as f64 - mid[0], v[1] as f64 - mid[1], v[2] as f64 - mid[2]]); q[0][0] * (q[1][1] * q[2][2] - q[1][2] * q[2][1]) - q[0][1] * (q[1][0] * q[2][2] - q[1][2] * q[2][0]) + q[0][2] * (q[1][0] * q[2][1] - q[1][1] * q[2][0]) }).sum::<f64>().abs() / 6.0;
    let (spread, axes) = eigen(m);
    let mut s = [0f64; 4];
    for (w, p) in &points {
        let q: [f64; 3] = std::array::from_fn(|i| p[0] * axes[i][0] + p[1] * axes[i][1] + p[2] * axes[i][2]);
        (0..3).for_each(|k| s[k] += w * q[k] * q[k] * q[k]);
        s[3] += w * q[0] * q[1] * q[2];
    }
    // Round things have no axes of their own, so nothing can be said about their left and right.
    let big = spread[2].max(1e-12);
    let round = (spread[1] - spread[0]) < big * 0.01 || (spread[2] - spread[1]) < big * 0.01;
    let unit = big.powf(1.5);
    let lean = if round { [0.0; 4] } else { [s[0].abs() / unit, s[1].abs() / unit, s[2].abs() / unit, if (s[3] / unit).abs() > 1e-3 { s[3] / unit } else { s[0] * s[1] * s[2] / unit.powi(3) }] };
    let (mut size, axes) = own_box(t);
    let full = (vol as f32 / (size[0] * size[1] * size[2]).max(1e-9)).min(1.0);
    // Round: as wide whichever way it is measured around its axis. Corners lie on the circle, sides inside it.
    let mut round = false;
    for (a, b) in [(1, 2), (0, 1)] {
        if !(0.6..0.83).contains(&full) || (size[a] - size[b]).abs() > size[a] * 0.09 {
            continue;
        }
        let wide: Vec<f32> = (0..36).map(|i| { let (s, c) = (i as f32 * 5f32).to_radians().sin_cos(); let d = add(mul(axes[a], c), mul(axes[b], s)); let r = t.iter().flatten().fold((f32::MAX, f32::MIN), |r, v| (r.0.min(dot(*v, d)), r.1.max(dot(*v, d)))); r.1 - r.0 }).collect();
        let (low, high) = wide.iter().fold((f32::MAX, 0f32), |r, &w| (r.0.min(w), r.1.max(w)));
        if low > high * 0.92 {
            (size[a], size[b], round) = (high, high, true);
            break;
        }
    }
    Shape { vol, area, spread, lean, size, full, round }
}

/// Eigenvalues, smallest first, with right-handed axes: Jacobi's turns.
fn eigen(mut m: [[f64; 3]; 3]) -> ([f64; 3], [[f64; 3]; 3]) {
    let mut v = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    for _ in 0..24 {
        for (p, q) in [(0, 1), (0, 2), (1, 2)] {
            if m[p][q].abs() < 1e-15 * (m[p][p] + m[q][q]).abs() {
                continue;
            }
            let th = (m[q][q] - m[p][p]) / (2.0 * m[p][q]);
            let t = if th < 0.0 { -1.0 } else { 1.0 } / (th.abs() + (th * th + 1.0).sqrt());
            let c = 1.0 / (t * t + 1.0).sqrt();
            let s = t * c;
            #[allow(clippy::needless_range_loop)]
            for k in 0..3 {
                (m[k][p], m[k][q]) = (c * m[k][p] - s * m[k][q], s * m[k][p] + c * m[k][q]);
            }
            for k in 0..3 {
                (m[p][k], m[q][k]) = (c * m[p][k] - s * m[q][k], s * m[p][k] + c * m[q][k]);
                (v[p][k], v[q][k]) = (c * v[p][k] - s * v[q][k], s * v[p][k] + c * v[q][k]);
            }
        }
    }
    let mut o = [0, 1, 2];
    o.sort_by(|&a, &b| m[a][a].total_cmp(&m[b][b]));
    let mut a = o.map(|i| v[i]);
    let c = [a[0][1] * a[1][2] - a[0][2] * a[1][1], a[0][2] * a[1][0] - a[0][0] * a[1][2], a[0][0] * a[1][1] - a[0][1] * a[1][0]];
    if c[0] * a[2][0] + c[1] * a[2][1] + c[2] * a[2][2] < 0.0 {
        a[2] = a[2].map(|x| -x);
    }
    (o.map(|i| m[i][i]), a)
}

/// Reads from the six sides of a screw or a nut which key or wrench turns it.
fn tool(t: &[Tri]) -> Option<String> {
    const KEYS: [f32; 11] = [1.5, 2.0, 2.5, 3.0, 4.0, 5.0, 6.0, 8.0, 10.0, 12.0, 14.0];
    const WRENCHES: [f32; 18] = [
        4.0, 5.0, 5.5, 7.0, 8.0, 10.0, 11.0, 13.0, 14.0, 15.0, 16.0, 17.0, 18.0, 19.0, 21.0, 22.0,
        24.0, 30.0,
    ];
    let (size, axes) = own_box(t);
    if size[1] > 60.0 || t.len() > 60_000 {
        return None;
    }
    for a in axes {
        let [p, q, _] = frame(a);
        let wide = |d: V| {
            t.iter().flatten().fold([f32::MAX, f32::MIN], |r, v| {
                [r[0].min(dot(*v, d)), r[1].max(dot(*v, d))]
            })
        };
        let (x, y) = (wide(p), wide(q));
        let c = [(x[0] + x[1]) / 2.0, (y[0] + y[1]) / 2.0];
        let across = (x[1] - x[0]).max(y[1] - y[0]);
        // The sides along the axis: which way each looks, and how far out it is; below zero it looks inwards.
        let mut sides: Vec<(f32, f32)> = vec![];
        for t in t {
            let n = cross(sub(t[1], t[0]), sub(t[2], t[0]));
            let long = dot(n, n).sqrt();
            if long < 1e-6 || dot(n, a).abs() > long * 0.02 {
                continue;
            }
            let n = [dot(n, p) / long, dot(n, q) / long];
            let out = (dot(t[0], p) - c[0]) * n[0] + (dot(t[0], q) - c[1]) * n[1];
            let angle = n[1].atan2(n[0]).to_degrees().rem_euclid(360.0);
            if !sides.iter().any(|s| {
                (s.1 - out).abs() < 0.02 + out.abs() * 0.01
                    && ((s.0 - angle + 540.0).rem_euclid(360.0) - 180.0).abs() < 1.5
            }) {
                sides.push((angle, out));
            }
            // A round thing of many faces has no six sides, whatever else it has.
            if sides.len() > 600 {
                return None;
            }
        }
        for &(from, out) in &sides {
            let six: Vec<f32> = sides
                .iter()
                .filter(|s| (s.1 - out).abs() < 0.03 + out.abs() * 0.015)
                .map(|s| (s.0 - from).rem_euclid(360.0))
                .collect();
            if six.len() != 6
                || !six.iter().all(|v| {
                    let r = v.rem_euclid(60.0);
                    !(2.0..=58.0).contains(&r)
                })
            {
                continue;
            }
            let flat = out.abs() * 2.0;
            let (list, by, what): (&[f32], f32, &str) = if out < 0.0 {
                (&KEYS, 0.13, "hex key")
            } else {
                (&WRENCHES, 0.21, "wrench")
            };
            // The key of a screw is not much smaller than its head: otherwise it is a hole for a nut.
            let near = list
                .iter()
                .filter(|k| (*k - flat).abs() <= by && (out > 0.0 || across < flat * 3.4))
                .min_by(|a, b| (*a - flat).abs().total_cmp(&(*b - flat).abs()));
            if let Some(k) = near {
                return Some(format!("{k} mm {what}"));
            }
        }
    }
    None
}

/// How far the lowest points of a part reach each way, and how high they are.
struct Foot {
    low: f32,
    reach: [f32; FEET],
}
/// Directions in which a thing may fall over.
const FEET: usize = 16;
fn way(i: usize) -> [f32; 2] {
    // The same on every computer: no sine is asked.
    const C: [f32; 5] = [
        1.0,
        0.923_879_5,
        std::f32::consts::FRAC_1_SQRT_2,
        0.382_683_43,
        0.0,
    ];
    let c = |i: usize| match i % 16 {
        k @ 0..=4 => C[k],
        k @ 5..=8 => -C[8 - k],
        k @ 9..=12 => -C[k - 8],
        k => C[16 - k],
    };
    [c(i), c(i + 12)]
}
fn foot(t: &[Tri]) -> Foot {
    let low = t.iter().flatten().fold(f32::MAX, |a, v| a.min(v[2]));
    let mut reach = [f32::MIN; FEET];
    for v in t.iter().flatten().filter(|v| v[2] < low + 0.2) {
        for (i, r) in reach.iter_mut().enumerate() {
            let d = way(i);
            *r = r.max(v[0] * d[0] + v[1] * d[1]);
        }
    }
    Foot { low, reach }
}

/// Puts parts of one shape together. Mirror images are two shapes.
fn kinds(parts: &[Part], shapes: &[Shape]) -> Vec<Kind> {
    let mut o: Vec<Kind> = vec![];
    let near = |a: f64, b: f64, by: f64| (a - b).abs() <= by * a.abs().max(b.abs()) + 1e-9;
    let alike = |a: &Shape, b: &Shape| {
        near(a.area, b.area, 0.004) && near(a.vol, b.vol, 0.004) && (0..3).all(|k| near(a.spread[k], b.spread[k], 0.008) && (a.lean[k] - b.lean[k]).abs() < 0.004 && (a.size[k] - b.size[k]).abs() < 0.05 + a.size[k] * 0.003) && (a.lean[3] * b.lean[3] >= 0.0 || (a.lean[3] - b.lean[3]).abs() < 1e-6)
    };
    for (i, s) in shapes.iter().enumerate() {
        match o.iter_mut().find(|k| alike(&shapes[k.parts[0]], s)) {
            Some(k) => k.parts.push(i),
            None => o.push(Kind {
                name: parts[i].name.clone(),
                parts: vec![i],
                size: s.size,
                full: s.full,
                round: s.round,
                tool: tool(&parts[i].tris),
            }),
        }
    }
    for k in &mut o {
        // "Leg.001", "Leg.002" and "Leg (3)" are all a leg.
        let short = |s: &str| s.trim_end_matches(|c: char| c.is_ascii_digit() || " ._-()#:".contains(c)).to_string();
        let n = &parts[k.parts[0]].name;
        if k.parts.len() > 1 && !short(n).is_empty() {
            k.name = short(n);
        }
    }
    o
}

/// A set of parts.
#[derive(Clone, PartialEq)]
struct Set(Vec<u64>);
impl Set {
    fn new(n: usize) -> Set {
        Set(vec![0; n.div_ceil(64)])
    }
    fn add(&mut self, i: usize) {
        self.0[i / 64] |= 1 << (i % 64);
    }
    fn del(&mut self, i: usize) {
        self.0[i / 64] &= !(1 << (i % 64));
    }
    fn has(&self, i: usize) -> bool {
        self.0[i / 64] >> (i % 64) & 1 == 1
    }
    fn meets(&self, o: &Set) -> bool {
        self.0.iter().zip(&o.0).any(|(a, b)| a & b != 0)
    }
    fn list(&self) -> Vec<usize> {
        (0..self.0.len() * 64).filter(|&i| self.has(i)).collect()
    }
    fn len(&self) -> usize {
        self.0.iter().map(|w| w.count_ones() as usize).sum()
    }
}

/// How parts stand in each other's way.
struct Ways {
    dirs: Vec<V>,
    /// `block[d][i]`: the parts that keep part i from sliding away along direction d.
    block: Vec<Vec<Set>>,
    /// How much of part i they cover, for things that only lock a little.
    grip: Vec<Vec<f32>>,
    touch: Vec<Set>,
    /// The parts that part i leaves behind squarely when it goes along d, and the area between them.
    back: Vec<Vec<Vec<(usize, f32)>>>,
}

/// Lines through each part along each direction, and what else they hit.
const RAYS: usize = 48;

fn ways(parts: &[Part], box_: &[[V; 2]]) -> Ways {
    let n = parts.len();
    // The axes, and any other way that many faces look.
    let mut dirs: Vec<V> = vec![[0.0, 0.0, 1.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
    let f = faces(&mut parts.iter().flat_map(|p| &p.tris));
    let whole: f32 = f.iter().map(|f| f.1).sum();
    for (d, a) in f.iter().take(12) {
        if dirs.len() < 8 && *a > whole * 0.02 && dirs.iter().all(|e| dot(*d, *e).abs() < 0.999) {
            dirs.push(*d);
        }
    }
    let jobs: Vec<(usize, usize)> = (0..dirs.len()).flat_map(|d| (0..n).map(move |i| (d, i))).collect();
    let all: Vec<_> = each(&jobs, |&(d, i)| look(parts, box_, dirs[d], i));
    let mut w = Ways { block: vec![vec![Set::new(n); n]; dirs.len() * 2], grip: vec![vec![0.0; n]; dirs.len() * 2], touch: vec![Set::new(n); n], back: vec![vec![vec![]; n]; dirs.len() * 2], dirs: dirs.iter().flat_map(|d| [*d, mul(*d, -1.0)]).collect() };
    for ((d, i), hits) in jobs.into_iter().zip(all) {
        for Hit { j, share, touch, back } in hits {
            for k in 0..2 {
                if share[k] > 0.0 {
                    w.block[d * 2 + k][i].add(j);
                    w.grip[d * 2 + k][i] += share[k];
                }
                if back[k] > 0.0 {
                    w.back[d * 2 + k][i].push((j, back[k]));
                }
            }
            if touch {
                w.touch[i].add(j);
                w.touch[j].add(i);
            }
        }
    }
    // Seen from the other part it is the same: what stops i going up stops j going down.
    for d in 0..dirs.len() {
        for i in 0..n {
            for j in 0..n {
                if w.block[d * 2][i].has(j) != w.block[d * 2 + 1][j].has(i) {
                    w.block[d * 2][i].add(j);
                    w.block[d * 2 + 1][j].add(i);
                }
            }
        }
    }
    w
}

/// Does `f` for each item, on all processors.
pub fn each<T: Sync, R: Send>(items: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let threads = if cfg!(target_arch = "wasm32") || items.len() < 2 { 1 } else { std::thread::available_parallelism().map_or(1, |n| n.get()).min(items.len()) };
    if threads == 1 {
        return items.iter().map(f).collect();
    }
    let (next, f) = (std::sync::atomic::AtomicUsize::new(0), &f);
    let mut o: Vec<(usize, R)> = std::thread::scope(|s| {
        let run = || {
            let mut mine = vec![];
            loop {
                let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some(t) = items.get(i) else { break mine };
                mine.push((i, f(t)));
            }
        };
        let h: Vec<_> = (0..threads).map(|_| s.spawn(run)).collect();
        h.into_iter().flat_map(|h| h.join().unwrap()).collect()
    });
    o.sort_by_key(|x| x.0);
    o.into_iter().map(|x| x.1).collect()
}

/// Two directions square to `d`.
pub fn frame(d: V) -> [V; 3] {
    let x = norm(cross(if d[2].abs() < 0.9 { [0.0, 0.0, 1.0] } else { [0.0, 1.0, 0.0] }, d));
    [x, cross(d, x), d]
}

/// What part j is to another along a direction: how much of it j blocks going up and going down, and the area on which it
/// lies against j at its lower and at its upper end.
struct Hit {
    j: usize,
    share: [f32; 2],
    touch: bool,
    back: [f32; 2],
}

/// Looks along direction d through part i.
fn look(parts: &[Part], box_: &[[V; 2]], d: V, i: usize) -> Vec<Hit> {
    let f = frame(d);
    let span = |b: &[V; 2]| {
        // The box seen in the frame.
        let (c, h) = (mul(add(b[0], b[1]), 0.5), mul(sub(b[1], b[0]), 0.5));
        let (m, r) = (f.map(|a| dot(a, c)), f.map(|a| (a[0] * h[0]).abs() + (a[1] * h[1]).abs() + (a[2] * h[2]).abs()));
        [sub(m, r), add(m, r)]
    };
    let own = parts[i].tris.iter().flatten().fold([[f32::MAX; 2], [f32::MIN; 2]], |b, v| {
        let p = [dot(*v, f[0]), dot(*v, f[1])];
        [[b[0][0].min(p[0]), b[0][1].min(p[1])], [b[1][0].max(p[0]), b[1][1].max(p[1])]]
    });
    let wide = [(own[1][0] - own[0][0]).max(1e-3), (own[1][1] - own[0][1]).max(1e-3)];
    // Long parts get lines closer together one way than the other.
    let step = wide.map(|w| w / RAYS as f32);
    let cast = |p: &Part| {
        let mut hits: Vec<(u32, f32, i8)> = vec![];
        for t in &p.tris {
            // In steps of the grid, moved a little so that lines miss the edges of straight parts.
            let q = t.map(|v| [(dot(v, f[0]) - own[0][0]) / step[0] - 0.5 + 0.0137, (dot(v, f[1]) - own[0][1]) / step[1] - 0.5 + 0.0219, dot(v, f[2])]);
            let (lx, hx) = (q[0][0].min(q[1][0]).min(q[2][0]).ceil().max(0.0), q[0][0].max(q[1][0]).max(q[2][0]).min(RAYS as f32 - 1.0));
            let (ly, hy) = (q[0][1].min(q[1][1]).min(q[2][1]).ceil().max(0.0), q[0][1].max(q[1][1]).max(q[2][1]).min(RAYS as f32 - 1.0));
            if lx > hx || ly > hy {
                continue;
            }
            let area = (q[1][0] - q[0][0]) * (q[2][1] - q[0][1]) - (q[1][1] - q[0][1]) * (q[2][0] - q[0][0]);
            if area.abs() < 1e-9 {
                continue;
            }
            // Order shared edges the same way for both triangles. The edge origin
            // and direction stay fixed while sampling this triangle's pixels.
            let sides = [(q[1], q[2]), (q[2], q[0]), (q[0], q[1])].map(|(a, b)| {
                let flip = (a[0], a[1]) > (b[0], b[1]);
                let (a, b) = if flip { (b, a) } else { (a, b) };
                (a, [b[0] - a[0], b[1] - a[1]], flip)
            });
            for y in ly as usize..=hy as usize {
                for x in lx as usize..=hx as usize {
                    let (px, py) = (x as f32, y as f32);
                    let w = sides.map(|(a, d, flip)| {
                        let s = d[0] * (py - a[1]) - d[1] * (px - a[0]);
                        if flip { -s } else { s }
                    });
                    if w.iter().all(|&v| v >= 0.0) && area > 0.0 || w.iter().all(|&v| v < 0.0) && area < 0.0 {
                        let z = (w[0] * q[0][2] + w[1] * q[1][2] + w[2] * q[2][2]) / (w[0] + w[1] + w[2]);
                        hits.push(((y * RAYS + x) as u32, z, if area > 0.0 { 1 } else { -1 }));
                    }
                }
            }
        }
        hits.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
        // Where each line is inside the part.
        let mut o: Vec<(u32, f32, f32)> = vec![];
        for g in hits.chunk_by(|a, b| a.0 == b.0) {
            let (mut n, mut from, begin) = (0i32, g[0].1, o.len());
            for h in g {
                if n == 0 {
                    from = h.1;
                }
                n += h.2 as i32;
                if n == 0 {
                    // Two shells drawn end to end, a shaft and its head, are one.
                    match o[begin..].last_mut() {
                        Some(l) if from - l.2 < 0.01 => l.2 = l.2.max(h.1),
                        _ => o.push((h.0, from, h.1)),
                    }
                }
            }
            if n != 0 {
                // Not closed here: take it as solid all through.
                o.truncate(begin);
                o.push((g[0].0, g[0].1, g[g.len() - 1].1));
            }
        }
        o
    };
    let me = cast(&parts[i]);
    if me.is_empty() {
        return vec![];
    }
    let b = &box_[i];
    let far = sub(b[1], b[0]);
    let small = far[0].min(far[1]).min(far[2]).max(0.01);
    let eps = (dot(far, far).sqrt() * 2e-3).min(small * 0.2).max(0.02);
    let lines = me.chunk_by(|a, b| a.0 == b.0).count() as f32;
    let mut out = vec![];
    for j in 0..parts.len() {
        let s = span(&box_[j]);
        if j == i || s[1][0] < own[0][0] || s[0][0] > own[1][0] || s[1][1] < own[0][1] || s[0][1] > own[1][1] {
            continue;
        }
        let it = cast(&parts[j]);
        let (mut up, mut down, mut touch, mut k, mut back, mut through) = (0, 0, 0, 0, [0; 2], 0);
        for m in me.chunk_by(|a, b| a.0 == b.0) {
            while k < it.len() && it[k].0 < m[0].0 {
                k += 1;
            }
            let (low, high) = (m[0].1, m[m.len() - 1].2);
            let (mut u, mut d, mut t) = (false, false, false);
            while k < it.len() && it[k].0 == m[0].0 {
                let (a, b) = (it[k].1, it[k].2);
                k += 1;
                let deep = m.iter().map(|m| m.2.min(b) - m.1.max(a)).fold(f32::MIN, f32::max);
                t |= deep > -eps * 2.0;
                back[0] += ((b - low).abs() < eps * 2.0) as u32;
                back[1] += ((a - high).abs() < eps * 2.0) as u32;
                // Parts drawn into each other, such as a screw in a board without a hole, stop each other only where there
                // is more to go through.
                if deep > eps && b > high + eps && a < low - eps {
                    through += 1;
                    continue;
                }
                u |= b > if deep > eps { high } else { low } + eps;
                d |= a < if deep > eps { low } else { high } - eps;
            }
            up += u as u32;
            down += d as u32;
            touch += t as u32;
        }
        // One that sticks out at both ends sits in a hole and slides either way, if this part is all around it.
        if (0..2).any(|k| s[0][k] < own[0][k] || s[1][k] > own[1][k]) {
            up += through;
            down += through;
        }
        // A line or two are the rims of round holes.
        let share = |n: u32| if n as f32 > (lines * 0.004).max(2.0) { n as f32 / lines } else { 0.0 };
        if up + down + touch > 0 {
            out.push(Hit { j, share: [share(up), share(down)], touch: touch > 2, back: back.map(|n| n as f32 * step[0] * step[1]) });
        }
    }
    out
}

struct Planner<'a> {
    w: &'a Ways,
    kind: Vec<usize>,
    vol: Vec<f32>,
    mid: Vec<V>,
    high: f32,
    wide: f32,
    /// Parts put on in one step at most.
    most: usize,
    parts: &'a [Part],
    rules: &'a Rules,
    bodies: OnceCell<Vec<Body>>,
    tries: Vec<OnceCell<[Vec<Way>; 3]>>,
    /// How far a part gets past another: part, other, kind of way (3: a turn alone), number of the way.
    known: RefCell<HashMap<(usize, usize, usize, usize), f32>>,
    /// Groups of `rules.together` that cannot be put on as one.
    split: RefCell<Vec<usize>>,
    /// With so many parts left no order keeps the rules, so they are let go for one step.
    loose: Cell<usize>,
    feet: Vec<Foot>,
    /// The way the last part came off, and what it was.
    last: Cell<(usize, usize)>,
}

/// Boxes of triangles opened for close looks in one plan. Beyond that the rest is left to the hands. The same on every computer.
const LOOKS: u64 = 100_000_000;
/// The same where there are many parts: one long thread among them is rare, and nobody should wait for it.
const LOOKS_MANY: u64 = 30_000_000;
/// What it costs, in the order of taking apart, when the rest falls over, when the way changes, and when the kind does.
/// A part as large as the largest costs 2, and the whole height 1.
const FALLS: f32 = 1.0;
const TURNS: f32 = 0.6;
const OTHER: f32 = 0.2;
/// Parts looked at closely when everything locks.
const TRIED: usize = 24;

/// A way off for some parts, and the joint it follows.
struct Off {
    parts: Vec<usize>,
    way: Way,
    joint: Option<usize>,
}

impl Planner<'_> {
    /// Do these parts hang together?
    fn whole(&self, s: &Set) -> bool {
        let all = s.list();
        let Some(&first) = all.first() else { return true };
        let (mut seen, mut todo) = (Set::new(self.kind.len()), vec![first]);
        seen.add(first);
        while let Some(i) = todo.pop() {
            for (k, w) in self.w.touch[i].0.iter().enumerate() {
                let mut new = w & s.0[k] & !seen.0[k];
                seen.0[k] |= new;
                while new != 0 {
                    todo.push(k * 64 + new.trailing_zeros() as usize);
                    new &= new - 1;
                }
            }
        }
        seen.len() == all.len()
    }
    /// The best way for a part to leave the others, if there is one: square off the face it lies against, rather up, and
    /// to the side it is on.
    fn free(&self, i: usize, left: &Set) -> Option<usize> {
        let w = self.w;
        let back: Vec<f32> = w.back.iter().map(|b| b[i].iter().filter(|x| left.has(x.0)).map(|x| x.1).sum()).collect();
        let most = back.iter().fold(1e-6f32, |a, &b| a.max(b));
        let mid = self.centre(left);
        let good = |d: usize| {
            let v = w.dirs[d];
            let slanted = v.iter().filter(|c| c.abs() > 0.01).count() > 1;
            back[d] / most * 2.0 + v[2] * 0.4 + (dot(sub(self.mid[i], mid), v) / self.wide).clamp(-1.0, 1.0) * 0.8 - slanted as u8 as f32 * 0.3
        };
        (0..w.dirs.len()).filter(|&d| !w.block[d][i].meets(left)).max_by(|&a, &b| good(a).total_cmp(&good(b)))
    }
    /// Would these stand by themselves on what is lowest of them, without one of them?
    fn stands(&self, all: &[usize], without: usize) -> bool {
        let l = || all.iter().copied().filter(|&i| i != without);
        let low = l().fold(f32::MAX, |a, i| a.min(self.feet[i].low));
        let (mut v, mut m, mut reach) = (0f32, [0f32; 2], [f32::MIN; FEET]);
        for i in l() {
            v += self.vol[i];
            (0..2).for_each(|k| m[k] += self.vol[i] * (self.mid[i][k] - self.mid[all[0]][k]));
            if self.feet[i].low < low + 0.2 {
                reach
                    .iter_mut()
                    .zip(&self.feet[i].reach)
                    .for_each(|(a, b)| *a = a.max(*b));
            }
        }
        let c: [f32; 2] = std::array::from_fn(|k| m[k] / v.max(1e-9) + self.mid[all[0]][k]);
        reach.iter().enumerate().all(|(i, r)| {
            let d = way(i);
            c[0] * d[0] + c[1] * d[1] <= r + 0.01
        })
    }
    fn centre(&self, s: &Set) -> V {
        let l = s.list();
        let v: f32 = l.iter().map(|&i| self.vol[i]).sum::<f32>().max(1e-9);
        mul(l.iter().fold([0.0; 3], |a, &i| add(a, mul(self.mid[i], self.vol[i]))), 1.0 / v)
    }
    /// Steps that build `left`, in order.
    fn build(&self, mut left: Set, deep: usize) -> Vec<Step> {
        let mut back = vec![];
        while left.len() > 1 {
            if let Some((g, d)) = self.unit(&left).filter(|_| deep < 32) {
                g.list().iter().for_each(|&i| left.del(i));
                let mut s = self.build(g.clone(), deep + 1);
                s.push(Step { on: left.list(), put: vec![(g.list(), self.w.dirs[d])], ..Default::default() });
                back.push(s);
                continue;
            }
            let all = left.list();
            let whole = self.whole(&left);
            let biggest = all.iter().fold(0f32, |a, &i| a.max(self.vol[i]));
            let mut best: Option<(f32, usize, usize)> = None;
            // With very many parts this look would take longest of all.
            let stood = all.len() <= 400 && self.stands(&all, usize::MAX);
            let last = self.last.get();
            for &i in &all {
                let Some(d) = self.free(i, &left) else { continue };
                let mut rest = left.clone();
                rest.del(i);
                if self.held(&[i], &rest) {
                    continue;
                }
                // Small things first, then high ones; and what stays must hang together.
                let apart = whole && !self.whole(&rest);
                let s = self.vol[i] / biggest * 2.0 - self.mid[i][2] / self.high.max(1e-3) - self.w.dirs[d][2] * 0.5 + if apart { 8.0 } else { 0.0 }
                    // What is left should not fall over while the rest goes on; then, one way and one kind after the other.
                    + if stood && !self.stands(&all, i) { FALLS } else { 0.0 }
                    + if d != last.0 { TURNS } else { 0.0 }
                    + if self.kind[i] != last.1 { OTHER } else { 0.0 };
                if best.is_none_or(|b| s < b.0 - 1e-4) {
                    best = Some((s, i, d));
                }
            }
            if let Some((_, i, d)) = best {
                self.last.set((d, self.kind[i]));
                // Its twins that are just as free come along in the same step.
                let mut put = vec![(vec![i], self.w.dirs[d])];
                left.del(i);
                for &j in all.iter().filter(|&&j| j != i && self.kind[j] == self.kind[i]) {
                    if put.len() == self.most || left.len() == 1 {
                        break;
                    }
                    let mut rest = left.clone();
                    rest.del(j);
                    let ok = (!whole || self.whole(&rest) || !self.whole(&left)) && !self.held(&[j], &rest);
                    if let (Some(d), true) = (self.free(j, &left), ok) {
                        // Two halves that hold each other are not twins that go on together.
                        if self.w.touch[j].meets(&rest) || !whole {
                            put.push((vec![j], self.w.dirs[d]));
                            left = rest;
                        }
                    }
                }
                put.reverse();
                back.push(vec![Step { on: left.list(), put, ..Default::default() }]);
                continue;
            }
            // No part comes off alone: look for a group that does.
            if let Some((g, d)) = self.group(&left).filter(|_| deep < 32) {
                g.list().iter().for_each(|&i| left.del(i));
                let mut s = self.build(g.clone(), deep + 1);
                s.push(Step { on: left.list(), put: vec![(g.list(), self.w.dirs[d])], ..Default::default() });
                back.push(s);
                continue;
            }
            // The grid sees no way out: look at the surfaces themselves.
            let off = self.close(&left);
            if !off.is_empty() {
                let mut steps = vec![];
                let (mut put, mut turns, mut play) = (vec![], vec![], 2f32);
                let joint = off[0].joint;
                for o in &off {
                    o.parts.iter().for_each(|&i| left.del(i));
                }
                for o in off.into_iter().rev() {
                    for &i in &o.parts {
                        for j in left.list() {
                            let b = self.bodies();
                            play = fit::play(&b[i], &b[j], o.way.dir, play);
                        }
                    }
                    if o.parts.len() > 1 {
                        let mut g = Set::new(self.kind.len());
                        o.parts.iter().for_each(|&i| g.add(i));
                        steps.extend(self.build(g, deep + 1));
                    }
                    put.push((o.parts, o.way.dir));
                    turns.push(o.way.turn);
                }
                steps.push(Step { on: left.list(), put, close: Some(turns), joint, play: Some(play).filter(|p| *p < 2.0), ..Default::default() });
                back.push(steps);
                continue;
            }
            // Perhaps only the rules lock it: then they cannot be kept here, and the plan says so.
            if self.loose.get() != left.len() && !(self.rules.before.is_empty() && self.rules.together.is_empty()) {
                self.loose.set(left.len());
                continue;
            }
            // Everything locks: take what is held least.
            let (i, d) = all.iter().flat_map(|&i| (0..self.w.dirs.len()).map(move |d| (i, d))).min_by(|a, b| (self.w.grip[a.1][a.0] + self.vol[a.0] / biggest * 0.1).total_cmp(&(self.w.grip[b.1][b.0] + self.vol[b.0] / biggest * 0.1))).unwrap();
            left.del(i);
            back.push(vec![Step { on: left.list(), put: vec![(vec![i], self.w.dirs[d])], tight: true, ..Default::default() }]);
        }
        back.into_iter().rev().flatten().collect()
    }
    /// Do the rules want these in place before something that stays, or not to go on alone?
    fn held(&self, off: &[usize], stay: &Set) -> bool {
        if off.len() + stay.len() == self.loose.get() {
            return false;
        }
        self.rules.early(&|i| off.contains(&i), &|i| stay.has(i))
            || self.rules.together.iter().enumerate().any(|(k, t)| !self.split.borrow().contains(&k) && t.iter().any(|i| off.contains(i)) && t.iter().any(|&i| stay.has(i)) && (0..self.kind.len()).any(|i| !t.contains(&i) && stay.has(i)))
    }
    /// A group that the rules want put on as one, and a way for it to leave.
    fn unit(&self, left: &Set) -> Option<(Set, usize)> {
        for (k, t) in self.rules.together.iter().enumerate() {
            if self.split.borrow().contains(&k) || t.len() < 2 || t.len() >= left.len() || !t.iter().all(|&i| left.has(i)) {
                continue;
            }
            let (mut g, mut rest) = (Set::new(self.kind.len()), left.clone());
            t.iter().for_each(|&i| { g.add(i); rest.del(i) });
            let free = |d: &usize| t.iter().all(|&i| !self.w.block[*d][i].meets(&rest));
            match (0..self.w.dirs.len()).filter(free).max_by(|&a, &b| self.w.dirs[a][2].total_cmp(&self.w.dirs[b][2])) {
                Some(d) if !self.rules.early(&|i| g.has(i), &|i| rest.has(i)) => return Some((g, d)),
                // Something else may have to come off first.
                _ if rest.list().iter().any(|&i| self.free(i, left).is_some() && !self.held(&[i], &{ let mut r = left.clone(); r.del(i); r })) => {}
                _ => self.split.borrow_mut().push(k),
            }
        }
        None
    }
    fn bodies(&self) -> &[Body] {
        self.bodies.get_or_init(|| each(self.parts, Body::new))
    }
    fn tired(&self) -> bool {
        self.bodies().iter().map(|b| b.work.load(std::sync::atomic::Ordering::Relaxed)).sum::<u64>() > if self.parts.len() > 24 { LOOKS_MANY } else { LOOKS }
    }
    /// mm that two parts may run into each other: round things made of flat faces always do a little.
    fn slack(&self, a: &Body, b: &Body) -> f32 {
        let thin = |b: &Body| (0..3).map(|k| b.bounds[1][k] - b.bounds[0][k]).fold(f32::MAX, f32::min);
        if self.rules.slack > 0.0 { self.rules.slack } else { (thin(a).min(thin(b)) * 0.1).clamp(0.005, 0.1) }
    }
    /// Parts that leave in a way the grid could not see: alone or as the moving side of a joint, and their twins with them.
    fn close(&self, left: &Set) -> Vec<Off> {
        let n = left.len();
        let b = self.bodies();
        if self.tired() {
            return vec![];
        }
        let without = |g: &[usize]| { let mut r = left.clone(); g.iter().for_each(|&i| r.del(i)); r };
        // A joint says that its parts belong together, however they are drawn there.
        for (k, j) in self.rules.joints.iter().enumerate() {
            let g: Vec<usize> = j.child.iter().copied().filter(|&i| left.has(i)).collect();
            let (rest, Some(axis)) = (without(&g), j.axis) else { continue };
            if g.is_empty() || g.len() == n || g.len() < j.child.len() || !j.on.iter().any(|&i| rest.has(i)) || self.held(&g, &rest) {
                continue;
            }
            let mut list: Vec<Way> = [axis, mul(axis, -1.0)].map(|dir| Way { turn: None, dir }).into();
            if j.kind != "prismatic" {
                for degrees in j.range.unwrap_or([-90.0, 90.0]).into_iter().filter(|a| a.abs() > 1.0 && a.abs() <= 360.0) {
                    let turn = Some(Turn { at: j.at, axis, degrees, pitch: 0.0 });
                    list.extend([axis, mul(axis, -1.0)].iter().chain(&self.w.dirs).map(|&dir| Way { turn, dir }));
                }
            }
            let pairs: Vec<(usize, usize)> = g.iter().flat_map(|&i| rest.list().into_iter().filter(|q| !j.on.contains(q)).map(move |q| (i, q))).collect();
            if let Some(&way) = list.iter().find(|w| pairs.iter().all(|&(i, q)| fit::clear(&b[i], &b[q], w, self.slack(&b[i], &b[q])))) {
                return vec![Off { parts: g, way, joint: Some(k) }];
            }
        }
        // Small and high ones first, as the grid does.
        let whole = self.whole(left);
        let mut all: Vec<(f32, usize)> = left.list().into_iter().filter_map(|i| {
            let rest = without(&[i]);
            let apart = whole && !self.whole(&rest);
            (b[i].closed && !self.held(&[i], &rest)).then(|| (self.vol[i] * if apart { 100.0 } else { 1.0 }, i))
        }).collect();
        all.sort_by(|a, b| a.0.total_cmp(&b.0));
        all.truncate(TRIED);
        for kind in 0..3 {
            for &(_, i) in &all {
                let Some(way) = self.way(i, &without(&[i]), kind) else { continue };
                let mut o = vec![Off { parts: vec![i], way, joint: None }];
                let mut rest = without(&[i]);
                for j in left.list().into_iter().filter(|&j| j != i && self.kind[j] == self.kind[i]) {
                    let mut r = rest.clone();
                    r.del(j);
                    if o.len() == self.most || r.len() == 0 || whole && !self.whole(&r) || self.held(&[j], &r) || !self.w.touch[j].meets(&r) {
                        continue;
                    }
                    if let Some(way) = self.way(j, &r, kind) {
                        o.push(Off { parts: vec![j], way, joint: None });
                        rest = r;
                    }
                }
                return o;
            }
        }
        vec![]
    }
    /// The first way of a kind (straight, turned, threaded) that takes part i past all the others.
    fn way(&self, i: usize, rest: &Set, kind: usize) -> Option<Way> {
        let b = self.bodies();
        let tries = self.tries[i].get_or_init(|| fit::ways(&self.parts[i], &self.w.dirs));
        // What it touches is most likely to be in the way.
        let mut others = rest.list();
        others.sort_by_key(|&j| !self.w.touch[i].has(j));
        // Asks once about each pair and way.
        let ask = |key: (usize, usize, usize, usize), f: &dyn Fn() -> f32| {
            if let Some(&r) = self.known.borrow().get(&key) {
                return r;
            }
            if self.tired() {
                // Unknown is no way out.
                return if key.2 == 4 { 1.0 } else { 0.0 };
            }
            let r = f();
            self.known.borrow_mut().insert(key, r);
            r
        };
        let slack = |j: usize| self.slack(&b[i], &b[j]);
        // Drawn into another by more than that, it goes nowhere. An open skin tells nothing, but only what is near matters.
        let near = |j: usize| (0..3).all(|k| b[i].bounds[0][k] <= b[j].bounds[1][k] && b[j].bounds[0][k] <= b[i].bounds[1][k]);
        if others.iter().any(|&j| near(j) && ask((i, j, 4, 0), &|| fit::stuck(&b[i], &b[j], slack(j)) as u8 as f32) > 0.0) {
            return None;
        }
        for (k, w) in tries[kind].iter().enumerate() {
            if kind == 2 {
                // How far a thread turns depends on what is there, so nothing is kept.
                let w = fit::unscrewed(&b[i], &others.iter().map(|&j| &b[j]).collect::<Vec<_>>(), *w);
                if !self.tired() && others.iter().all(|&j| fit::clear(&b[i], &b[j], &w, slack(j))) {
                    return Some(w);
                }
                continue;
            }
            // Most turned places do not let go either, and that shows sooner than a turn that jams.
            if !others.iter().all(|&j| ask((i, j, kind, k), &|| fit::slides(&b[i], &b[j], w, slack(j)) as u8 as f32) > 0.0) {
                continue;
            }
            // One sweep about each axis, each way round, tells of all angles.
            if let Some(t) = w.turn {
                let same = |v: &Way| v.turn.is_some_and(|v| v.at == t.at && v.axis == t.axis && (v.degrees > 0.0) == (t.degrees > 0.0));
                let id = tries[kind].iter().position(same).unwrap();
                let all = Turn { degrees: 180f32.copysign(t.degrees), ..t };
                if !others.iter().all(|&j| ask((i, j, 3, id), &|| fit::turns(&b[i], &b[j], &all, slack(j))) >= t.degrees.abs() - 1e-3) {
                    continue;
                }
            }
            return Some(*w);
        }
        None
    }
    /// The smallest group that moves away as one: start with a part, add what blocks it, and what blocks that.
    fn group(&self, left: &Set) -> Option<(Set, usize)> {
        let mut best: Option<(Set, usize)> = None;
        let n = left.len();
        for d in 0..self.w.dirs.len() {
            for i in left.list() {
                let (mut g, mut todo) = (Set::new(self.kind.len()), vec![i]);
                g.add(i);
                while let Some(k) = todo.pop() {
                    for j in 0..self.kind.len() {
                        if left.has(j) && !g.has(j) && self.w.block[d][k].has(j) {
                            g.add(j);
                            todo.push(j);
                        }
                    }
                }
                let (m, up) = (g.len(), self.w.dirs[d][2]);
                let kept = || { let mut r = left.clone(); g.list().iter().for_each(|&i| r.del(i)); self.held(&g.list(), &r) };
                if m < n && self.whole(&g) && best.as_ref().is_none_or(|b| (m, -up) < (b.0.len(), -self.w.dirs[b.1][2])) && !kept() {
                    best = Some((g, d));
                }
            }
        }
        best
    }
}

pub fn plan(parts: &[Part], most: usize) -> Plan {
    plan_with(parts, most, &Rules::default())
}

/// Plans with what is known of joints and order.
pub fn plan_with(parts: &[Part], most: usize, rules: &Rules) -> Plan {
    let shapes = each(parts, |p| shape(&p.tris));
    let kinds = kinds(parts, &shapes);
    let box_: Vec<[V; 2]> = parts.iter().map(|p| bounds(&p.tris)).collect();
    let n = parts.len();
    let mut kind = vec![0; n];
    kinds.iter().enumerate().for_each(|(k, v)| v.parts.iter().for_each(|&i| kind[i] = k));
    let w = ways(parts, &box_);
    let mut all = Set::new(n);
    (0..n).for_each(|i| all.add(i));
    let vol = shapes
        .iter()
        .map(|s| (s.vol as f32).max(s.size[0] * s.size[1] * s.size[2] * 0.02))
        .collect();
    let p = Planner {
        w: &w,
        kind,
        vol,
        mid: box_.iter().map(|b| mul(add(b[0], b[1]), 0.5)).collect(),
        high: box_.iter().fold(0.0, |a, b| a.max(b[1][2])),
        wide: box_
            .iter()
            .flat_map(|b| (0..3).map(|k| b[1][k] - b[0][k]))
            .fold(1e-3, f32::max),
        most: most.max(1),
        parts,
        rules,
        bodies: OnceCell::new(),
        tries: (0..n).map(|_| OnceCell::new()).collect(),
        known: Default::default(),
        split: Default::default(),
        loose: Cell::new(0),
        feet: each(parts, |p| foot(&p.tris)),
        last: Cell::new((usize::MAX, usize::MAX)),
    };
    let mut steps = p.build(all, 0);
    let mut broken = vec![];
    // What a later step shuts off, for whoever wants to change the order or the design.
    let mut open: Vec<(usize, usize)> = vec![];
    let mut whole = false;
    for k in 0..steps.len() {
        let new: Vec<usize> = steps[k]
            .put
            .iter()
            .flat_map(|p| p.0.iter().copied())
            .collect();
        let there: Vec<usize> = steps[k].on.iter().chain(&new).copied().collect();
        let mut now = Set::new(n);
        there.iter().for_each(|&i| now.add(i));
        steps[k].falls = !p.stands(&there, usize::MAX);
        whole = there.len() == n && !steps[k].falls;
        open.extend(
            steps[k]
                .put
                .iter()
                .filter(|g| g.0.len() == 1)
                .map(|g| (g.0[0], k)),
        );
        let shut: Vec<_> = open
            .iter()
            .copied()
            .filter(|&(i, s)| {
                s < k
                    && now.has(i)
                    && !steps[s].tight
                    && steps[s].close.is_none()
                    && (0..w.dirs.len()).all(|d| w.block[d][i].meets(&now))
            })
            .collect();
        open.retain(|x| !shut.contains(x));
        shut.into_iter()
            .for_each(|(i, s)| steps[s].shut.push((i, k)));
    }
    // A thing that never stands, such as a door, is held or lies all the while: nothing to say.
    // And what is built apart, to be put on as one, can lie on the table.
    let apart: Vec<bool> = (0..steps.len())
        .map(|k| {
            steps[k + 1..]
                .iter()
                .flat_map(|s| &s.put)
                .any(|g| g.0.len() > 1 && steps[k].on.iter().all(|i| g.0.contains(i)))
        })
        .collect();
    steps
        .iter_mut()
        .zip(apart)
        .filter(|s| s.1)
        .for_each(|s| s.0.falls = false);
    if !whole {
        steps.iter_mut().for_each(|s| s.falls = false);
    }
    let said = |l: &[usize]| parts[l[0]].name.clone();
    for (k, s) in steps.iter_mut().enumerate() {
        let new: Vec<usize> = s.put.iter().flat_map(|p| p.0.iter().copied()).collect();
        // The step that brings the two sides of a joint together makes it.
        s.joint = s.joint.or_else(|| rules.joints.iter().position(|j| { let two = |a: &[usize], b: &[usize]| j.child.iter().any(|i| a.contains(i)) && j.on.iter().any(|i| b.contains(i)); two(&new, &s.on) || two(&s.on, &new) }));
        for (a, b) in &rules.before {
            if let (Some(i), Some(_)) = (a.iter().find(|i| new.contains(i)), b.iter().find(|i| s.on.contains(i))) {
                broken.push(format!("step {}: {} goes on after {}", k + 1, parts[*i].name, said(b)));
            }
        }
    }
    broken.extend(p.split.borrow().iter().map(|&k| format!("{} cannot go on as one with what belongs to it", said(&rules.together[k]))));
    Plan { kinds, steps, joints: rules.joints.clone(), broken }
}
