//! Looks closely where the grid of `plan` sees no way out: moves the real surfaces of one part past those of another, in
//! straight lines at any angle, turning, turning and then pulling, and along a thread.

use crate::draw::Solid;
use crate::load::{Part, Tri, V, add, cross, dot, faces, frame_of, mul, norm, pairs, sub, weld};
use crate::plan::{each, frame};
use std::sync::atomic::{AtomicU64, Ordering};

/// A turn as a part comes off, before it slides away: `pitch` mm along the axis for each full turn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Turn {
    pub at: V,
    pub axis: V,
    pub degrees: f32,
    pub pitch: f32,
}
impl Turn {
    /// Where a point is after a share of the turn.
    pub fn put(&self, v: V, share: f32) -> V {
        let a = self.degrees * share;
        add(add(self.at, spin(sub(v, self.at), self.axis, a)), mul(self.axis, self.pitch * a / 360.0))
    }
}

/// Sine and cosine of degrees by plain sums. Those of the system differ in the last digit from one computer to the next.
fn sin_cos(degrees: f32) -> (f32, f32) {
    let quarter = (degrees as f64 / 90.0).round();
    let x = (degrees as f64 - quarter * 90.0) * (std::f64::consts::PI / 180.0);
    let q = x * x;
    let s = x * (1.0 - q / 6.0 * (1.0 - q / 20.0 * (1.0 - q / 42.0 * (1.0 - q / 72.0))));
    let c = 1.0 - q / 2.0 * (1.0 - q / 12.0 * (1.0 - q / 30.0 * (1.0 - q / 56.0)));
    let (s, c) = match quarter.rem_euclid(4.0) as u8 { 0 => (s, c), 1 => (c, -s), 2 => (-s, -c), _ => (-c, s) };
    (s as f32, c as f32)
}

/// A direction turned about an axis.
pub fn spin(v: V, axis: V, degrees: f32) -> V {
    let (s, c) = sin_cos(degrees);
    add(add(mul(v, c), mul(cross(axis, v), s)), mul(axis, dot(axis, v) * (1.0 - c)))
}

/// How a part leaves: turned first if it must be, then straight along `dir`.
#[derive(Clone, Copy, Debug)]
pub struct Way {
    pub turn: Option<Turn>,
    pub dir: V,
}

struct Node {
    b: [V; 2],
    /// The first triangle of a leaf, or the second child; the first child is next in the list.
    at: u32,
    n: u32,
}

/// A part made ready for asking what is inside it.
pub struct Body {
    tris: Vec<Tri>,
    nodes: Vec<Node>,
    edges: Vec<[V; 2]>,
    /// Points spread over the surface, and the way it looks there.
    points: Vec<(V, V)>,
    pub bounds: [V; 2],
    /// Without holes in its skin; only then is there an inside.
    pub closed: bool,
    /// Boxes opened so far while this part moved.
    pub work: AtomicU64,
}

fn around(p: impl IntoIterator<Item = V>) -> [V; 2] {
    p.into_iter().fold([[f32::MAX; 3], [f32::MIN; 3]], |b, v| [std::array::from_fn(|k| b[0][k].min(v[k])), std::array::from_fn(|k| b[1][k].max(v[k]))])
}
fn apart(a: &[V; 2], b: &[V; 2], by: f32) -> bool {
    (0..3).any(|k| a[0][k] > b[1][k] + by || b[0][k] > a[1][k] + by)
}

thread_local! {
    /// Boxes opened by this thread: the cost of a look, the same on every computer.
    static COST: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// One look that opens more boxes than this is given up: the parts count as in each other's way.
const LOOK: u64 = 20_000_000;
/// Points on the surface of a part, and edges of it, that are looked at.
const POINTS: f32 = 600.0;
const EDGES: usize = 3000;

impl Body {
    pub fn new(p: &Part) -> Body {
        let mut tris = p.tris.clone();
        let mut nodes = vec![];
        fn grow(t: &mut [Tri], from: usize, nodes: &mut Vec<Node>) {
            let b = around(t.iter().flatten().copied());
            let me = nodes.len();
            nodes.push(Node { b, at: from as u32, n: t.len() as u32 });
            if t.len() <= 4 {
                return;
            }
            let far = sub(b[1], b[0]);
            let k = (0..3).max_by(|&i, &j| far[i].total_cmp(&far[j])).unwrap();
            let half = t.len() / 2;
            t.select_nth_unstable_by(half, |a, b| (a[0][k] + a[1][k] + a[2][k]).total_cmp(&(b[0][k] + b[1][k] + b[2][k])));
            let (l, r) = t.split_at_mut(half);
            grow(l, from, nodes);
            (nodes[me].at, nodes[me].n) = (nodes.len() as u32, 0);
            grow(r, from + half, nodes);
        }
        grow(&mut tris, 0, &mut nodes);
        let big = |t: &Tri| { let c = cross(sub(t[1], t[0]), sub(t[2], t[0])); (norm(c), dot(c, c).sqrt() / 2.0) };
        let cell = p.tris.iter().map(|t| big(t).1).sum::<f32>() / POINTS;
        let (mut points, mut sum, mut n) = (vec![], cell / 2.0, 0u32);
        for t in &p.tris {
            let (way, area) = big(t);
            sum += area;
            while sum >= cell && cell > 0.0 {
                sum -= cell;
                n += 1;
                // Spread evenly, and the same on every computer.
                let (mut u, mut v) = ((n as f32 * 0.754_877_7).fract(), (n as f32 * 0.569_840_3).fract());
                if u + v > 1.0 {
                    (u, v) = (1.0 - u, 1.0 - v);
                }
                points.push((add(t[0], add(mul(sub(t[1], t[0]), u), mul(sub(t[2], t[0]), v))), way));
            }
        }
        let s = Solid::new(p);
        // Of very fine parts the longest edges, spread evenly where they are alike.
        let mut edges: Vec<[V; 2]> = s.edges().map(|(a, b)| [a, b]).collect();
        if edges.len() > EDGES {
            let long = |e: &[V; 2]| { let d = sub(e[1], e[0]); dot(d, d) };
            edges.sort_by(|a, b| long(b).total_cmp(&long(a)));
            let rest = edges.split_off(EDGES / 2);
            edges.extend(rest.iter().step_by(rest.len().div_ceil(EDGES / 2)));
        }
        Body { edges, bounds: s.bounds, points, closed: pairs(&weld(&p.tris)).1.is_empty(), work: AtomicU64::new(0), tris, nodes }
    }

    /// Calls `f` with the triangles in every box that `want` says yes to.
    fn walk(&self, mut want: impl FnMut(&[V; 2]) -> bool, mut f: impl FnMut(&Tri) -> bool) {
        // The halves are even, so the tree is never deeper than the number of triangles has bits.
        let (mut todo, mut len, mut cost) = ([0u32; 40], 1, 0);
        while len > 0 {
            len -= 1;
            cost += 1;
            let i = todo[len];
            let n = &self.nodes[i as usize];
            if !want(&n.b) {
                continue;
            }
            if n.n == 0 && self.tris.len() > 4 {
                (todo[len], todo[len + 1]) = (n.at, i + 1);
                len += 2;
            } else if self.tris[n.at as usize..(n.at + n.n) as usize].iter().any(&mut f) {
                break;
            }
        }
        COST.set(COST.get() + cost);
    }

    /// Where the line from a along d goes through the surface, up to `most` times d; and whether in or out.
    fn cross(&self, a: V, d: V, most: f32) -> Vec<(f32, i32)> {
        let mut o = vec![];
        let hit = |b: &[V; 2]| {
            let (mut lo, mut hi) = (0f32, most);
            for k in 0..3 {
                if d[k].abs() < 1e-12 {
                    if a[k] < b[0][k] || a[k] > b[1][k] {
                        return false;
                    }
                } else {
                    let (p, q) = ((b[0][k] - a[k]) / d[k], (b[1][k] - a[k]) / d[k]);
                    (lo, hi) = (lo.max(p.min(q) - 1e-5), hi.min(p.max(q) + 1e-5));
                }
            }
            lo <= hi
        };
        self.walk(hit, |t| {
            let (e, f) = (sub(t[1], t[0]), sub(t[2], t[0]));
            let p = cross(d, f);
            let det = dot(e, p);
            if det.abs() < 1e-12 {
                return false;
            }
            let s = sub(a, t[0]);
            let u = dot(s, p) / det;
            let q = cross(s, e);
            let (v, w) = (dot(d, q) / det, dot(f, q) / det);
            if u >= 0.0 && v >= 0.0 && u + v <= 1.0 && (0.0..=most).contains(&w) {
                o.push((w, if det > 0.0 { 1 } else { -1 }));
            }
            false
        });
        o
    }
    fn inside(&self, p: V) -> bool {
        if !self.within(p, 0.0) {
            return false;
        }
        // The shortest ways out, a little askew; a line that meets an edge may count it twice, so another must say the same.
        let (mut k, mut out) = (0, f32::MAX);
        for i in 0..6 {
            let far = (self.bounds[i / 3][i % 3] - p[i % 3]).abs();
            if far < out {
                (k, out) = (i, far);
            }
        }
        let through = |u: f32, v: f32| {
            let mut d = [0.0; 3];
            (d[k % 3], d[(k + 1) % 3], d[(k + 2) % 3]) = (if k < 3 { -1.0 } else { 1.0 }, u, v);
            self.cross(p, d, f32::MAX).iter().map(|h| h.1).sum::<i32>() != 0
        };
        through(0.071_3, 0.043_7) && through(-0.057_9, 0.091_1)
    }
    /// How far the surface is from a point; `most` if that is farther.
    pub fn near(&self, p: V, most: f32) -> f32 {
        let best = std::cell::Cell::new(most * most);
        let out = |b: &[V; 2]| (0..3).map(|k| (b[0][k] - p[k]).max(p[k] - b[1][k]).max(0.0).powi(2)).sum::<f32>() < best.get();
        self.walk(out, |t| {
            best.set(best.get().min(away(p, t)));
            false
        });
        best.get().sqrt()
    }
    /// How deep a point is inside; 0 outside.
    fn deep(&self, p: V) -> f32 {
        if self.inside(p) { self.near(p, 1e9) } else { 0.0 }
    }
    /// Is the point inside, and farther than `by` from the surface?
    fn sunk(&self, p: V, by: f32) -> bool {
        self.within(p, by) && self.near(p, by) >= by && self.inside(p)
    }
    fn within(&self, p: V, by: f32) -> bool {
        (0..3).all(|k| p[k] >= self.bounds[0][k] + by && p[k] <= self.bounds[1][k] - by)
    }
}

/// The square of the distance from a point to a triangle.
fn away(p: V, t: &Tri) -> f32 {
    let line = |a: V, b: V| {
        let d = sub(b, a);
        let q = sub(sub(p, a), mul(d, (dot(sub(p, a), d) / dot(d, d).max(1e-20)).clamp(0.0, 1.0)));
        dot(q, q)
    };
    let n = cross(sub(t[1], t[0]), sub(t[2], t[0]));
    let nn = dot(n, n);
    if nn > 1e-20 && (0..3).all(|k| dot(cross(sub(t[(k + 1) % 3], t[k]), sub(p, t[k])), n) >= 0.0) {
        return dot(n, sub(p, t[0])).powi(2) / nn;
    }
    line(t[0], t[1]).min(line(t[1], t[2])).min(line(t[2], t[0]))
}

/// Do edges or the surface of `a`, moved by `go`, run deeper than `by` inside `b`? `go` keeps shapes as they are.
fn pierces(a: &Body, go: &impl Fn(V) -> V, b: &Body, by: f32) -> bool {
    a.points.iter().any(|p| b.sunk(go(p.0), by))
        || a.edges.iter().any(|e| {
            if COST.get() > LOOK {
                return true;
            }
            let (p, q) = (go(e[0]), go(e[1]));
            if apart(&around([p, q]), &b.bounds, -by) {
                return false;
            }
            let d = sub(q, p);
            let mut at: Vec<f32> = b.cross(p, d, 1.0).iter().map(|h| h.0).collect();
            // Of what does not cross the skin anywhere, the points above tell which side it is on.
            if at.is_empty() {
                return false;
            }
            at.extend([0.0, 1.0]);
            at.sort_by(f32::total_cmp);
            let long = dot(d, d).sqrt();
            // Between two crossings all of it is inside, or none.
            at.windows(2).any(|w| {
                let spot = |s: f32| add(p, mul(d, w[0] + (w[1] - w[0]) * s));
                (w[1] - w[0]) * long > by && [0.5, 0.2, 0.8].iter().map(|s| spot(*s)).find(|m| b.within(*m, by) && b.near(*m, by) >= by).is_some_and(|m| b.inside(m))
            })
        })
}

/// The part after some of its way: the turn done to `share`, then `far` mm along.
fn moved(w: &Way, share: f32, far: f32) -> (impl Fn(V) -> V + use<'_>, impl Fn(V) -> V + use<'_>) {
    let slide = mul(w.dir, far);
    let there = move |v: V| add(w.turn.map_or(v, |t| t.put(v, share)), slide);
    let back = move |v: V| {
        let v = sub(v, slide);
        w.turn.map_or(v, |t| {
            let a = t.degrees * share;
            add(t.at, spin(sub(sub(v, mul(t.axis, t.pitch * a / 360.0)), t.at), t.axis, -a))
        })
    };
    (there, back)
}
fn clash(a: &Body, b: &Body, w: &Way, share: f32, far: f32, by: f32) -> bool {
    let (there, back) = moved(w, share, far);
    let c: [V; 8] = std::array::from_fn(|i| there(std::array::from_fn(|k| a.bounds[i >> k & 1][k])));
    if apart(&around(c), &b.bounds, -by) {
        return false;
    }
    COST.set(0);
    let hit = pierces(a, &there, b, by) || pierces(b, &back, a, by);
    // The edges and points themselves cost something too.
    a.work.fetch_add(COST.get() + (a.edges.len() + b.edges.len()) as u64, Ordering::Relaxed);
    hit
}

/// Are two parts drawn into each other by more than `by`? Then no way out can be told from the surfaces.
pub fn stuck(a: &Body, b: &Body, by: f32) -> bool {
    !(a.closed && b.closed) || clash(a, b, &Way { turn: None, dir: [0.0, 0.0, 1.0] }, 0.0, 0.0, by)
}

fn extent(b: impl Iterator<Item = V>, d: V) -> [f32; 2] {
    b.fold([f32::MAX, f32::MIN], |r, v| [r[0].min(dot(v, d)), r[1].max(dot(v, d))])
}

/// More places than this along a way are too many to look at: then it counts as shut.
const PLACES: f32 = 1500.0;

/// Is there no clash at any of these places? Those far along are looked at first: that is where most ways are shut.
fn open(a: &Body, b: &Body, n: usize, clash: impl Fn(usize) -> bool + Sync) -> bool {
    let first = [n / 4, n / 2, 1, n];
    if first.iter().any(|&i| i > 0 && clash(i)) {
        return false;
    }
    let all: Vec<usize> = (2..n).filter(|i| !first.contains(i)).collect();
    // Threads cost more than small parts do.
    let many = if a.edges.len() + b.edges.len() > 1500 { 24 } else { 1 };
    all.chunks(many).all(|c| !each(c, |&i| clash(i)).contains(&true))
}

/// How far `a` turns past `b` before they meet, in degrees, up to the whole turn.
pub fn turns(a: &Body, b: &Body, t: &Turn, by: f32) -> f32 {
    let thin = |b: &[V; 2]| (0..3).map(|k| b[1][k] - b[0][k]).fold(f32::MAX, f32::min);
    // The farthest point may not jump over anything either part could hide.
    let r = a.tris.iter().flatten().map(|v| { let d = cross(sub(*v, t.at), t.axis); dot(d, d) }).fold(0.0, f32::max).sqrt();
    let step = (thin(&a.bounds).min(thin(&b.bounds)) * 0.45 / r.max(1e-3)).to_degrees().min(if t.pitch == 0.0 { 7.5 } else { 20.0 });
    let n = (t.degrees.abs() / step.max(1e-3)).ceil().max(1.0);
    let w = Way { turn: Some(*t), dir: t.axis };
    let clash = |i: usize| clash(a, b, &w, i as f32 / n, 0.0, by);
    if n > PLACES {
        0.0
    } else if t.pitch != 0.0 {
        if open(a, b, n as usize, clash) { t.degrees.abs() } else { 0.0 }
    } else {
        t.degrees.abs() * ((1..=n as usize).find(|&i| clash(i)).unwrap_or(n as usize + 1) - 1) as f32 / n
    }
}

/// Can `a`, turned already, slide past `b`, giving `by` mm?
pub fn slides(a: &Body, b: &Body, w: &Way, by: f32) -> bool {
    let (at_a, at_b) = (extent(a.tris.iter().flatten().map(|v| w.turn.map_or(*v, |t| t.put(*v, 1.0))), w.dir), extent(b.tris.iter().flatten().copied(), w.dir));
    let far = at_b[1] - at_a[0];
    if far <= by {
        return true;
    }
    // Steps shorter than either part is long, so that they meet somewhere if one is in the way of the other.
    let n = (far / ((at_a[1] - at_a[0]).min(at_b[1] - at_b[0]) * 0.45).max(1e-3)).ceil().max(8.0);
    n <= PLACES && [0.02, 0.1, 0.4].iter().all(|s| !clash(a, b, w, 1.0, s * far / n, by)) && open(a, b, n as usize, |i| clash(a, b, w, 1.0, far * i as f32 / n, by))
}

/// Can `a` leave `b` this way?
pub fn clear(a: &Body, b: &Body, w: &Way, by: f32) -> bool {
    slides(a, b, w, by) && w.turn.is_none_or(|t| turns(a, b, &t, by) >= t.degrees.abs() - 1e-3)
}

/// How deep two parts are inside each other as drawn, in mm.
pub fn overlap(a: &Body, b: &Body) -> f32 {
    if !a.closed || !b.closed || apart(&a.bounds, &b.bounds, 0.0) {
        return 0.0;
    }
    let one = |a: &Body, b: &Body| {
        let edge = a.edges.iter().flat_map(|e| {
            let d = sub(e[1], e[0]);
            let mut at: Vec<f32> = b.cross(e[0], d, 1.0).iter().map(|h| h.0).collect();
            at.extend([0.0, 1.0]);
            at.sort_by(f32::total_cmp);
            at.windows(2).map(|w| add(e[0], mul(d, (w[0] + w[1]) / 2.0))).collect::<Vec<_>>()
        });
        edge.chain(a.points.iter().map(|p| p.0)).map(|p| b.deep(p)).fold(0.0, f32::max)
    };
    one(a, b).max(one(b, a))
}

/// The smallest gap between two parts, up to `most`: from corners and points of each to the surface of the other.
pub fn gap(a: &Body, b: &Body, most: f32) -> f32 {
    let one = |a: &Body, b: &Body, most: f32| a.edges.iter().flatten().copied().chain(a.points.iter().map(|p| p.0)).fold(most, |m, p| b.near(p, m));
    if apart(&a.bounds, &b.bounds, most) { most } else { let m = one(a, b, most); one(b, a, m) }
}

/// The room at the sides of a part that goes along `d`, up to `most`: the least gap to `b` square to that.
pub fn play(a: &Body, b: &Body, d: V, most: f32) -> f32 {
    let one = |a: &Body, b: &Body| {
        a.points.iter().filter(|p| dot(p.1, d).abs() < 0.3).fold(most, |m, (p, n)| {
            // Only surfaces that face each other.
            let out = norm(sub(*n, mul(d, dot(*n, d))));
            b.cross(sub(*p, mul(out, 0.2)), out, m + 0.2).iter().filter(|h| h.1 > 0).fold(m, |m, h| m.min((h.0 - 0.2).max(0.0)))
        })
    };
    one(a, b).min(one(b, a))
}

/// The middles of round shapes, holes too, that run along `d`; those with most sides first.
fn rounds(tris: &[Tri], d: V) -> Vec<V> {
    let [x, y, _] = frame(d);
    let mut side: Vec<(f32, [f32; 2], [f32; 2])> = vec![];
    for t in tris {
        let c = cross(sub(t[1], t[0]), sub(t[2], t[0]));
        let area = dot(c, c).sqrt();
        let n = mul(c, 1.0 / area.max(1e-20));
        if area <= 1e-9 || dot(n, d).abs() > 0.02 {
            continue;
        }
        let n = [dot(n, x), dot(n, y)];
        let along = extent(t.iter().map(|v| [dot(*v, x), dot(*v, y), 0.0]), [-n[1], n[0], 0.0]);
        let (off, m) = (dot(t[0], x) * n[0] + dot(t[0], y) * n[1], (along[0] + along[1]) / 2.0);
        side.push((area, [n[0] * off - n[1] * m, n[1] * off + n[0] * m], n));
    }
    side.sort_by(|a, b| b.0.total_cmp(&a.0));
    side.truncate(96);
    let mut votes: Vec<([f32; 2], f32, u32)> = vec![];
    for (i, a) in side.iter().enumerate() {
        for b in &side[i + 1..] {
            let det = a.2[0] * b.2[1] - a.2[1] * b.2[0];
            if det.abs() < 0.05 {
                continue;
            }
            let g = [b.1[0] - a.1[0], b.1[1] - a.1[1]];
            let (s, t) = ((g[0] * b.2[1] - g[1] * b.2[0]) / det, (g[0] * a.2[1] - g[1] * a.2[0]) / det);
            if (s - t).abs() > s.abs() * 0.03 || s.abs() < 0.2 {
                continue;
            }
            let c = [a.1[0] + a.2[0] * s, a.1[1] + a.2[1] * s];
            match votes.iter().position(|v| (v.0[0] - c[0]).hypot(v.0[1] - c[1]) < v.1 * 0.02) {
                Some(v) => votes[v].2 += 1,
                None if votes.len() < 64 => votes.push((c, s.abs(), 1)),
                None => {}
            }
        }
    }
    votes.retain(|v| v.2 >= 12);
    votes.sort_by_key(|v| std::cmp::Reverse(v.2));
    votes.iter().take(2).map(|v| add(mul(x, v.0[0]), mul(y, v.0[1]))).collect()
}

/// Threads by their pitch: ISO coarse and fine, then those of printed caps and lids.
const PITCH: [f32; 15] = [0.5, 0.7, 0.8, 1.0, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0, 3.5, 4.0, 5.0, 6.0, 8.0];

const ANGLES: [f32; 7] = [15.0, 30.0, 45.0, 60.0, 90.0, 120.0, 180.0];

/// Ways worth trying for a part: straight ones first, then turns, then threads.
pub fn ways(p: &Part, dirs: &[V]) -> [Vec<Way>; 3] {
    let mut d: Vec<V> = vec![];
    for v in dirs.iter().copied().chain(frame_of(&p.tris)).chain(faces(&mut p.tris.iter()).into_iter().take(8).map(|f| f.0)) {
        if d.len() < 14 && d.iter().all(|e| dot(*e, v).abs() < 0.9995) {
            d.push(v);
        }
    }
    let both: Vec<V> = d.iter().flat_map(|v| [*v, mul(*v, -1.0)]).collect();
    let mut axes: Vec<(V, V)> = vec![];
    for v in &d {
        for at in rounds(&p.tris, *v) {
            if axes.len() < 4 {
                axes.push((at, *v));
            }
        }
    }
    let mut turns = vec![];
    for &(at, axis) in &axes {
        for degrees in ANGLES.iter().flat_map(|a| [*a, -a]) {
            let turn = Some(Turn { at, axis, degrees, pitch: 0.0 });
            turns.extend(both.iter().filter(|v| dot(**v, axis).abs() > 0.999).chain(both.iter().filter(|v| dot(**v, axis).abs() < 0.02)).take(8).map(|&dir| Way { turn, dir }));
        }
    }
    let mut threads = vec![];
    for &(at, axis) in &axes {
        let e = extent(p.tris.iter().flatten().copied(), axis);
        for axis in [axis, mul(axis, -1.0)] {
            // Right-handed first: turned against the clock it comes towards you.
            for hand in [1.0, -1.0] {
                threads.extend(PITCH.iter().filter(|q| **q < (e[1] - e[0])).map(|q| Way { turn: Some(Turn { at, axis, degrees: 360.0 * hand, pitch: q * hand }), dir: axis }));
            }
        }
    }
    [both.into_iter().map(|dir| Way { turn: None, dir }).collect(), turns, threads]
}

/// The turns a thread needs to let go of `b`: the way with its full angle.
pub fn unscrewed(a: &Body, others: &[&Body], w: Way) -> Way {
    let Some(mut t) = w.turn.filter(|t| t.pitch != 0.0) else { return w };
    let low = extent(a.tris.iter().flatten().copied(), t.axis);
    // Only what is around the axis holds the thread.
    let top = others.iter().filter(|b| !apart(&a.bounds, &b.bounds, 0.0)).map(|b| extent(b.tris.iter().flatten().copied(), t.axis)[1]).fold(low[0], f32::max).min(low[1]);
    t.degrees = ((top - low[0]) / t.pitch.abs() * 360.0).max(90.0).copysign(t.degrees);
    Way { turn: Some(t), ..w }
}
