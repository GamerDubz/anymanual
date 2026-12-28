//! Works out how to build a thing by taking it apart in thought: a part that slides away freely comes off, and the
//! manual is that film run backwards.

use crate::load::{Part, Tri, V, add, bounds, cross, dot, faces, mul, norm, own_box, sub};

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
}

#[derive(Clone, Debug)]
pub struct Step {
    /// What is already in place.
    pub on: Vec<usize>,
    /// What is put on: groups of parts that move as one, and the way each comes off again.
    pub put: Vec<(Vec<usize>, V)>,
    /// Nothing slides together here: the parts lock into each other.
    pub tight: bool,
}

#[derive(Clone, Debug)]
pub struct Plan {
    pub kinds: Vec<Kind>,
    pub steps: Vec<Step>,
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
            None => o.push(Kind { name: parts[i].name.clone(), parts: vec![i], size: s.size, full: s.full, round: s.round }),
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
    fn centre(&self, s: &Set) -> V {
        let l = s.list();
        let v: f32 = l.iter().map(|&i| self.vol[i]).sum::<f32>().max(1e-9);
        mul(l.iter().fold([0.0; 3], |a, &i| add(a, mul(self.mid[i], self.vol[i]))), 1.0 / v)
    }
    /// Steps that build `left`, in order.
    fn build(&self, mut left: Set, deep: usize) -> Vec<Step> {
        let mut back = vec![];
        while left.len() > 1 {
            let all = left.list();
            let whole = self.whole(&left);
            let biggest = all.iter().fold(0f32, |a, &i| a.max(self.vol[i]));
            let mut best: Option<(f32, usize, usize)> = None;
            for &i in &all {
                let Some(d) = self.free(i, &left) else { continue };
                let mut rest = left.clone();
                rest.del(i);
                // Small things first, then high ones; and what stays must hang together.
                let apart = whole && !self.whole(&rest);
                let s = self.vol[i] / biggest * 2.0 - self.mid[i][2] / self.high.max(1e-3) - self.w.dirs[d][2] * 0.5 + if apart { 8.0 } else { 0.0 };
                if best.is_none_or(|b| s < b.0 - 1e-4) {
                    best = Some((s, i, d));
                }
            }
            if let Some((_, i, d)) = best {
                // Its twins that are just as free come along in the same step.
                let mut put = vec![(vec![i], self.w.dirs[d])];
                left.del(i);
                for &j in all.iter().filter(|&&j| j != i && self.kind[j] == self.kind[i]) {
                    if put.len() == self.most || left.len() == 1 {
                        break;
                    }
                    let mut rest = left.clone();
                    rest.del(j);
                    let ok = !whole || self.whole(&rest) || !self.whole(&left);
                    if let (Some(d), true) = (self.free(j, &left), ok) {
                        // Two halves that hold each other are not twins that go on together.
                        if self.w.touch[j].meets(&rest) || !whole {
                            put.push((vec![j], self.w.dirs[d]));
                            left = rest;
                        }
                    }
                }
                put.reverse();
                back.push(vec![Step { on: left.list(), put, tight: false }]);
                continue;
            }
            // No part comes off alone: look for a group that does.
            if let Some((g, d)) = self.group(&left).filter(|_| deep < 32) {
                g.list().iter().for_each(|&i| left.del(i));
                let mut s = self.build(g.clone(), deep + 1);
                s.push(Step { on: left.list(), put: vec![(g.list(), self.w.dirs[d])], tight: false });
                back.push(s);
                continue;
            }
            // Everything locks: take what is held least.
            let (i, d) = all.iter().flat_map(|&i| (0..self.w.dirs.len()).map(move |d| (i, d))).min_by(|a, b| (self.w.grip[a.1][a.0] + self.vol[a.0] / biggest * 0.1).total_cmp(&(self.w.grip[b.1][b.0] + self.vol[b.0] / biggest * 0.1))).unwrap();
            left.del(i);
            back.push(vec![Step { on: left.list(), put: vec![(vec![i], self.w.dirs[d])], tight: true }]);
        }
        back.into_iter().rev().flatten().collect()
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
                if m < n && self.whole(&g) && best.as_ref().is_none_or(|b| (m, -up) < (b.0.len(), -self.w.dirs[b.1][2])) {
                    best = Some((g, d));
                }
            }
        }
        best
    }
}

pub fn plan(parts: &[Part], most: usize) -> Plan {
    let shapes = each(parts, |p| shape(&p.tris));
    let kinds = kinds(parts, &shapes);
    let box_: Vec<[V; 2]> = parts.iter().map(|p| bounds(&p.tris)).collect();
    let n = parts.len();
    let mut kind = vec![0; n];
    kinds.iter().enumerate().for_each(|(k, v)| v.parts.iter().for_each(|&i| kind[i] = k));
    let w = ways(parts, &box_);
    let mut all = Set::new(n);
    (0..n).for_each(|i| all.add(i));
    let vol = shapes.iter().map(|s| (s.vol as f32).max(s.size[0] * s.size[1] * s.size[2] * 0.02)).collect();
    let p = Planner { w: &w, kind, vol, mid: box_.iter().map(|b| mul(add(b[0], b[1]), 0.5)).collect(), high: box_.iter().fold(0.0, |a, b| a.max(b[1][2])), wide: box_.iter().flat_map(|b| (0..3).map(|k| b[1][k] - b[0][k])).fold(1e-3, f32::max), most: most.max(1) };
    let steps = p.build(all, 0);
    Plan { kinds, steps }
}
