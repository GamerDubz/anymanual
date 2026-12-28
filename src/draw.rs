//! Draws parts as clean line art: what is in front hides what is behind, down to single lines.

use crate::fit::{Turn, spin};
use crate::load::{Part, V, add, bounds, cross, dot, frame_of, mul, norm, pairs, sub, weld};

/// Colours, by number: see `page::COLOURS`.
pub const INK: u8 = 0;
pub const SOFT: u8 = 1;
/// Three shades of what is already there, then three of what is new.
pub const OLD: u8 = 2;
pub const NEW: u8 = 5;
pub const ARROW: u8 = 8;
pub const PAPER: u8 = 9;

/// Something on a page; places are in points from the top left.
#[derive(Clone, Debug)]
pub enum Op {
    /// An area with holes: a point is inside if an odd number of loops go around it.
    Fill(u8, Vec<Vec<[f32; 2]>>),
    /// Width, colour, dashed, points.
    Line(f32, u8, bool, Vec<[f32; 2]>),
    /// Place of its left end on the base line, size, bold, colour, text.
    Text([f32; 2], f32, bool, u8, String),
}

/// An edge of a part with the faces on its two sides.
struct Edge {
    a: V,
    b: V,
    n: [V; 2],
    sharp: bool,
}

/// A part made ready for drawing.
pub struct Solid {
    tris: Vec<([V; 3], V)>,
    edges: Vec<Edge>,
    pub bounds: [V; 2],
}
impl Solid {
    pub fn new(p: &Part) -> Solid {
        let face = |t: &[V; 3]| cross(sub(t[1], t[0]), sub(t[2], t[0]));
        let normals: Vec<V> = p.tris.iter().map(|t| norm(face(t))).collect();
        let (two, one) = pairs(&weld(&p.tris));
        // Both triangles hold the edge; find it by the corners they share.
        let shared = |a: &[V; 3], b: &[V; 3]| (0..3).map(|k| (a[k], a[(k + 1) % 3])).find(|e| b.contains(&e.0) && b.contains(&e.1));
        let mut edges = vec![];
        for (i, j) in two {
            let (n, m) = (normals[i as usize], normals[j as usize]);
            let c = dot(n, m);
            // Flat: never seen.
            if c > 0.9999 {
                continue;
            }
            if let Some((a, b)) = shared(&p.tris[i as usize], &p.tris[j as usize]) {
                edges.push(Edge { a, b, n: [n, m], sharp: c < 0.85 });
            }
        }
        edges.extend(one.iter().map(|&(t, k)| {
            let (t, n) = (&p.tris[t as usize], normals[t as usize]);
            Edge { a: t[k as usize], b: t[(k as usize + 1) % 3], n: [n, n], sharp: true }
        }));
        Solid { tris: p.tris.iter().copied().zip(normals).collect(), edges, bounds: bounds(&p.tris) }
    }
    /// Both ends of every edge that is not flat.
    pub fn edges(&self) -> impl Iterator<Item = (V, V)> {
        self.edges.iter().map(|e| (e.a, e.b))
    }
    /// Both ends of every edge that is always drawn.
    pub fn sharp(&self) -> impl Iterator<Item = V> {
        self.edges.iter().filter(|e| e.sharp).flat_map(|e| [e.a, e.b])
    }
}

/// Where the eye is: turned around the upright axis, and above (or below) the floor. Degrees.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub turn: f32,
    pub tilt: f32,
}
impl View {
    /// Right, up, and towards the eye.
    pub fn axes(self) -> [V; 3] {
        let ((s, c), (st, ct)) = (self.turn.to_radians().sin_cos(), self.tilt.to_radians().sin_cos());
        [[c, s, 0.0], [-s * st, c * st, ct], [s * ct, -c * ct, st]]
    }
}

/// One part in a picture: which, turned and then moved by how much, and whether it is new.
#[derive(Clone, Copy)]
pub struct Item {
    pub part: usize,
    pub by: V,
    pub new: bool,
    pub turn: Option<Turn>,
}
impl Item {
    #[inline]
    fn put(&self, v: V) -> V {
        add(self.turn.map_or(v, |t| t.put(v, 1.0)), self.by)
    }
    #[inline]
    fn face(&self, n: V) -> V {
        self.turn.map_or(n, |t| spin(n, t.axis, t.degrees))
    }
}

/// The picture area: a scale, and what lands in its middle.
struct Lens {
    ax: [V; 3],
    k: f32,
    mid: [f32; 2],
    w: usize,
    h: usize,
}
impl Lens {
    fn fit(solids: &[Solid], items: &[Item], view: View, w: usize, h: usize, most: f32) -> Lens {
        let ax = view.axes();
        let mut b = [[f32::MAX; 2], [f32::MIN; 2]];
        for i in items {
            let s = &solids[i.part].bounds;
            for c in 0..8 {
                let v: V = i.put(std::array::from_fn(|k| s[c >> k & 1][k]));
                #[allow(clippy::needless_range_loop)]
                for k in 0..2 {
                    let p = dot(v, ax[k]);
                    b = [std::array::from_fn(|q| if q == k { b[0][q].min(p) } else { b[0][q] }), std::array::from_fn(|q| if q == k { b[1][q].max(p) } else { b[1][q] })];
                }
            }
        }
        let k = ((w as f32 - 8.0) / (b[1][0] - b[0][0]).max(1e-3)).min((h as f32 - 8.0) / (b[1][1] - b[0][1]).max(1e-3)).min(most);
        Lens { ax, k, mid: [(b[0][0] + b[1][0]) / 2.0, (b[0][1] + b[1][1]) / 2.0], w, h }
    }
    /// Pixels from the top left, and nearness in pixels.
    #[inline]
    fn see(&self, v: V) -> V {
        [self.w as f32 / 2.0 + (dot(v, self.ax[0]) - self.mid[0]) * self.k, self.h as f32 / 2.0 - (dot(v, self.ax[1]) - self.mid[1]) * self.k, dot(v, self.ax[2]) * self.k]
    }
}

/// How near the nearest thing is at each pixel, and its mark.
struct Sheet {
    deep: Vec<f32>,
    mark: Vec<u16>,
}

fn paint<const TRACK_NEW: bool>(solids: &[Solid], items: &[Item], l: &Lens, mark: impl Fn(&Item, usize, V) -> u16) -> (Sheet, usize) {
    let mut s = Sheet { deep: vec![f32::MIN; l.w * l.h], mark: vec![0; l.w * l.h] };
    let mut new_pixels = if TRACK_NEW { vec![false; l.w * l.h] } else { Vec::new() };
    for (n, i) in items.iter().enumerate() {
        for (t, normal) in &solids[i.part].tris {
            let q = t.map(|v| l.see(i.put(v)));
            let area = (q[1][0] - q[0][0]) * (q[2][1] - q[0][1]) - (q[1][1] - q[0][1]) * (q[2][0] - q[0][0]);
            if area.abs() < 1e-6 {
                continue;
            }
            let lo = |k: usize| (q[0][k].min(q[1][k]).min(q[2][k]) - 0.5).ceil().max(0.0);
            let hi = |k: usize, m: usize| (q[0][k].max(q[1][k]).max(q[2][k]) - 0.5).min(m as f32 - 1.0);
            let (x0, x1, y0, y1) = (lo(0), hi(0, l.w), lo(1), hi(1, l.h));
            if x0 > x1 || y0 > y1 {
                continue;
            }
            // Nearness is a plane: z0 + x zx + y zy; so is each corner's weight.
            let r = 1.0 / area;
            let plane = |f: [f32; 3]| {
                let (a, b) = (f[1] - f[0], f[2] - f[0]);
                let gx = (a * (q[2][1] - q[0][1]) - b * (q[1][1] - q[0][1])) * r;
                let gy = (b * (q[1][0] - q[0][0]) - a * (q[2][0] - q[0][0])) * r;
                (f[0] - q[0][0] * gx - q[0][1] * gy, gx, gy)
            };
            let z = plane([q[0][2], q[1][2], q[2][2]]);
            let w = [plane([1.0, 0.0, 0.0]), plane([0.0, 1.0, 0.0]), plane([0.0, 0.0, 1.0])];
            let m = mark(i, n, i.face(*normal));
            for y in y0 as usize..=y1 as usize {
                let py = y as f32 + 0.5;
                // The stretch of this row inside all three sides.
                let (mut a, mut b) = (x0 + 0.5, x1.floor() + 0.5);
                for p in &w {
                    let c = p.0 + py * p.2;
                    if p.1.abs() < 1e-12 {
                        if c < -1e-4 {
                            b = -1.0;
                        }
                    } else if p.1 > 0.0 {
                        a = a.max((-1e-4 - c) / p.1);
                    } else {
                        b = b.min((-1e-4 - c) / p.1);
                    }
                }
                let mut x = (a - 0.5).ceil().max(0.0) as usize;
                while x as f32 + 0.5 <= b && x < l.w {
                    let d = z.0 + (x as f32 + 0.5) * z.1 + py * z.2;
                    let at = y * l.w + x;
                    if TRACK_NEW && i.new && d > f32::MIN {
                        new_pixels[at] = true;
                    }
                    if d > s.deep[at] {
                        s.deep[at] = d;
                        s.mark[at] = m;
                    }
                    x += 1;
                }
            }
        }
    }
    (s, new_pixels.into_iter().filter(|&covered| covered).count())
}

/// Pixels to a point of paper.
const FINE: f32 = 3.0;

/// Draws the items into a box `w` by `h` points with its corner at `at`; `most` is the largest scale, in points to a mm.
/// Returns also where places in the model land on the page.
pub fn picture<'a>(solids: &[Solid], items: &[Item], view: View, at: [f32; 2], (w, h): (f32, f32), most: f32, o: &mut Vec<Op>) -> impl Fn(V) -> [f32; 2] + use<'a> {
    let l = Lens::fit(solids, items, view, (w * FINE) as usize, (h * FINE) as usize, most * FINE);
    let light = norm(add(add(mul(l.ax[1], 0.9), mul(l.ax[2], 0.35)), mul(l.ax[0], -0.35)));
    let (s, _) = paint::<false>(solids, items, &l, |i, _, n| {
        // A surface seen from behind is the inside of an open part.
        let b = dot(n, light) * if dot(n, l.ax[2]) < 0.0 { -1.0 } else { 1.0 };
        (if i.new { NEW } else { OLD }) as u16 + if b > 0.55 { 0 } else if b > 0.05 { 1 } else { 2 }
    });
    let to = move |p: [f32; 2]| [at[0] + p[0] / FINE, at[1] + p[1] / FINE];
    let mut starts: [Vec<_>; (NEW + 3 - OLD) as usize] = std::array::from_fn(|_| Vec::new());
    // A loop starts at an exposed top edge. Gather these once for all colours.
    for (y, row) in s.mark.chunks(l.w.max(1)).enumerate() {
        for (x, &m) in row.iter().enumerate() {
            if m != 0 && (y == 0 || s.mark[(y - 1) * l.w + x] != m) {
                starts[(m - u16::from(OLD)) as usize].push((x as i32, y as i32));
            }
        }
    }
    for (c, starts) in (OLD..NEW + 3).zip(starts) {
        let loops = outline(&s.mark, l.w, l.h, c as u16, &starts);
        if !loops.is_empty() {
            o.push(Op::Fill(c, loops.into_iter().map(|l| l.into_iter().map(to).collect()).collect()));
        }
    }
    for new in [false, true] {
        for i in items.iter().filter(|i| i.new == new) {
            for e in &solids[i.part].edges {
                let f = e.n.map(|n| dot(i.face(n), l.ax[2]));
                // Sharp edges show wherever they are in sight, soft ones where the shape turns away.
                if !(e.sharp || (f[0] > 0.0) != (f[1] > 0.0)) || f[0] < -1e-3 && f[1] < -1e-3 && e.n[0] != e.n[1] {
                    continue;
                }
                let (a, b) = (l.see(i.put(e.a)), l.see(i.put(e.b)));
                in_sight(&s, &l, a, b, |p, q| o.push(Op::Line(if new { 0.9 } else { 0.6 }, INK, false, vec![to(p), to(q)])));
            }
        }
    }
    join(o);
    let (ax, k, mid) = (l.ax, l.k / FINE, l.mid);
    move |v: V| [at[0] + w / 2.0 + (dot(v, ax[0]) - mid[0]) * k, at[1] + h / 2.0 - (dot(v, ax[1]) - mid[1]) * k]
}

/// Calls `f` with each stretch of a line that nothing hides.
fn in_sight(s: &Sheet, l: &Lens, a: V, b: V, mut f: impl FnMut([f32; 2], [f32; 2])) {
    let d = sub(b, a);
    let len = d[0].hypot(d[1]);
    if len < 0.3 {
        return;
    }
    let n = (len / 1.5).ceil().max(1.0) as usize;
    let at = |i: usize| add(a, mul(d, i as f32 / n as f32));
    let clear = |i: usize| {
        let p = add(a, mul(d, (i as f32 + 0.5) / n as f32));
        let (x, y) = (p[0] as i32, p[1] as i32);
        // The line lies on the rim of what it belongs to: look at the pixels around it too.
        (-1..=1).any(|dy| {
            (-1..=1).any(|dx| {
                let (x, y) = (x + dx, y + dy);
                x < 0 || y < 0 || x >= l.w as i32 || y >= l.h as i32 || s.deep[y as usize * l.w + x as usize] <= p[2] + 1.8
            })
        })
    };
    let mut from = None;
    for i in 0..=n {
        match (from, i < n && clear(i)) {
            (None, true) => from = Some(i),
            (Some(k), false) => {
                // Specks are where a hidden line grazes a rim.
                if (i - k) as f32 * len / n as f32 > 4.0 || (k == 0 && i == n) {
                    let (p, q) = (at(k), at(i));
                    f([p[0], p[1]], [q[0], q[1]]);
                }
                from = None;
            }
            _ => {}
        }
    }
}

/// Strings single strokes that meet end to end into longer lines, so that files are small and corners are clean.
fn join(o: &mut Vec<Op>) {
    use std::collections::HashMap;
    let key = |p: &[f32; 2], w: f32| ((p[0] * 20.0).round() as i32, (p[1] * 20.0).round() as i32, w.to_bits());
    let mut ends: HashMap<_, Vec<usize>> = HashMap::new();
    let (strokes, mut rest): (Vec<_>, Vec<_>) = std::mem::take(o).into_iter().partition(|p| matches!(p, Op::Line(_, INK, false, v) if v.len() == 2));
    let mut strokes: Vec<(f32, [[f32; 2]; 2])> = strokes.into_iter().filter_map(|p| if let Op::Line(w, _, _, v) = p { Some((w, [v[0], v[1]])) } else { None }).collect();
    // The same edge of two parts side by side is one line.
    let mut seen = std::collections::HashSet::new();
    strokes.retain(|(w, v)| {
        let (a, b) = (key(&v[0], *w), key(&v[1], *w));
        a != b && seen.insert((a.min(b), a.max(b)))
    });
    for (i, (w, v)) in strokes.iter().enumerate() {
        v.iter().for_each(|p| ends.entry(key(p, *w)).or_default().push(i));
    }
    let mut used = vec![false; strokes.len()];
    for i in 0..strokes.len() {
        if used[i] {
            continue;
        }
        used[i] = true;
        let w = strokes[i].0;
        let mut line = std::collections::VecDeque::from(strokes[i].1);
        for back in [false, true] {
            loop {
                let end = if back { line[0] } else { line[line.len() - 1] };
                let Some(&j) = ends[&key(&end, w)].iter().find(|&&j| !used[j]) else { break };
                used[j] = true;
                let v = strokes[j].1;
                let next = if key(&v[0], w) == key(&end, w) { v[1] } else { v[0] };
                if back { line.push_front(next) } else { line.push_back(next) }
            }
        }
        rest.push(Op::Line(w, INK, false, line.into()));
    }
    // Thin lines first, so that new parts stand out.
    rest.sort_by_key(|p| match p {
        Op::Fill(..) => 0,
        Op::Line(w, INK, false, _) => 1 + (w * 100.0) as u32,
        _ => 1000,
    });
    *o = rest;
}

/// The outlines of all pixels with a mark, as loops.
fn outline(mark: &[u16], w: usize, h: usize, m: u16, starts: &[(i32, i32)]) -> Vec<Vec<[f32; 2]>> {
    if starts.is_empty() {
        return Vec::new();
    }
    let has = |x: i32, y: i32| x >= 0 && y >= 0 && x < w as i32 && y < h as i32 && mark[y as usize * w + x as usize] == m;
    let mut done = vec![0u8; (w + 1) * (h + 1)];
    let mut loops = vec![];
    // Walk along every top side not walked yet, with the area on the right hand.
    for &(x, y) in starts {
        if done[y as usize * (w + 1) + x as usize] & 1 != 0 {
            continue;
        }
        let (mut p, mut d, mut l) = ((x, y), 0usize, vec![]);
        loop {
            let step = [(1, 0), (0, 1), (-1, 0), (0, -1)];
            let mask = &mut done[p.1 as usize * (w + 1) + p.0 as usize];
            if *mask >> d & 1 == 1 {
                break;
            }
            *mask |= 1 << d;
            l.push([p.0 as f32, p.1 as f32]);
            p = (p.0 + step[d].0, p.1 + step[d].1);
            // The pixels ahead on the left and on the right.
            let (left, right) = match d {
                0 => ((p.0, p.1 - 1), (p.0, p.1)),
                1 => ((p.0, p.1), (p.0 - 1, p.1)),
                2 => ((p.0 - 1, p.1), (p.0 - 1, p.1 - 1)),
                _ => ((p.0 - 1, p.1 - 1), (p.0, p.1 - 1)),
            };
            if !has(right.0, right.1) {
                d = (d + 1) % 4;
            } else if has(left.0, left.1) {
                d = (d + 3) % 4;
            }
        }
        if l.len() > 8 {
            let l = smooth(&l, 0.8);
            if l.len() > 2 {
                loops.push(l);
            }
        }
    }
    loops
}

/// Leaves out points of a closed loop that lie within `by` of the line without them.
fn smooth(l: &[[f32; 2]], by: f32) -> Vec<[f32; 2]> {
    let far = (0..l.len()).max_by(|&a, &b| { let d = |i: usize| (l[i][0] - l[0][0]).hypot(l[i][1] - l[0][1]); d(a).total_cmp(&d(b)) }).unwrap();
    let mut keep = vec![false; l.len() + 1];
    (keep[0], keep[far]) = (true, true);
    let at = |i: usize| l[i % l.len()];
    let mut todo = vec![(0, far), (far, l.len())];
    while let Some((a, b)) = todo.pop() {
        let (p, q) = (at(a), at(b));
        let (dx, dy) = (q[0] - p[0], q[1] - p[1]);
        let len = dx.hypot(dy).max(1e-6);
        let Some((i, d)) = (a + 1..b).map(|i| (i, ((at(i)[0] - p[0]) * dy - (at(i)[1] - p[1]) * dx).abs() / len)).max_by(|x, y| x.1.total_cmp(&y.1)) else { continue };
        if d > by {
            keep[i] = true;
            todo.extend([(a, i), (i, b)]);
        }
    }
    (0..l.len()).filter(|&i| keep[i]).map(at).collect()
}

/// Of some views the one that shows the new parts, and the places they go to, best.
pub fn best_view(solids: &[Solid], items: &[Item], ends: &[V], last: View) -> View {
    let mut best = (f32::MIN, last);
    for tilt in [28.0, -28.0] {
        for turn in [-35.0, 35.0, 145.0, -145.0] {
            let v = View { turn, tilt };
            let l = Lens::fit(solids, items, v, 220, 220, f32::MAX);
            let (s, whole) = paint::<true>(solids, items, &l, |i, n, _| if i.new { n as u16 + 1 } else { 0 });
            let seen = s.mark.iter().filter(|&&m| m > 0).count() as f32 / whole.max(1) as f32;
            let hit = ends.iter().filter(|&&e| {
                let p = l.see(e);
                let (x, y) = (p[0] as usize, p[1] as usize);
                x < l.w && y < l.h && s.deep[y * l.w + x] < p[2] + 3.0
            });
            let hit = hit.count() as f32 / ends.len().max(1) as f32;
            let score = seen + hit * 0.7 + if v == last { 0.25 } else { 0.0 } - if tilt < 0.0 { 0.3 } else { 0.0 } - if turn.abs() > 90.0 { 0.1 } else { 0.0 };
            if score > best.0 + 1e-4 {
                best = (score, v);
            }
        }
    }
    best.1
}

/// Turns a single part so that its length lies across and its broad face is seen.
pub fn lay_down(p: &Part) -> Part {
    let f = frame_of(&p.tris);
    Part { name: p.name.clone(), tris: p.tris.iter().map(|t| t.map(|v| [dot(v, f[0]), dot(v, f[1]), dot(v, f[2])])).collect() }
}

/// The cut through one part: its number, the loops, and whether they all close.
pub type Cut = (usize, Vec<Vec<[f32; 2]>>, bool);

/// A cut through parts: for each its number, loops where the plane meets it, and whether those close.
/// The plane goes through `at` along `x` and `y`.
pub fn section(parts: &[Part], which: &[usize], at: V, [x, y]: [V; 2]) -> Vec<Cut> {
    let n = cross(x, y);
    // A hair aside, so that the cut does not run along faces.
    let off = dot(at, n) + 0.013;
    let mut o = vec![];
    for &i in which {
        let mut ends: Vec<[[f32; 2]; 2]> = vec![];
        for t in &parts[i].tris {
            let d = t.map(|v| dot(v, n) - off);
            let mut p = vec![];
            for k in 0..3 {
                let (a, b) = (k, (k + 1) % 3);
                if (d[a] > 0.0) != (d[b] > 0.0) {
                    // From the lower end, so that neighbours find the same point.
                    let (a, b) = if d[a] < d[b] { (a, b) } else { (b, a) };
                    let v = add(t[a], mul(sub(t[b], t[a]), d[a] / (d[a] - d[b])));
                    p.push([dot(v, x), dot(v, y)]);
                }
            }
            if p.len() == 2 && p[0] != p[1] {
                ends.push([p[0], p[1]]);
            }
        }
        if ends.is_empty() {
            continue;
        }
        let key = |p: [f32; 2]| ((p[0] * 500.0).round() as i64, (p[1] * 500.0).round() as i64);
        let mut from: std::collections::HashMap<_, Vec<usize>> = Default::default();
        ends.iter().enumerate().for_each(|(i, e)| e.iter().for_each(|p| from.entry(key(*p)).or_default().push(i)));
        let (mut used, mut loops, mut whole) = (vec![false; ends.len()], vec![], true);
        for i in 0..ends.len() {
            if std::mem::replace(&mut used[i], true) {
                continue;
            }
            let mut l = ends[i].to_vec();
            while key(l[0]) != key(l[l.len() - 1]) {
                let end = key(l[l.len() - 1]);
                let Some(&j) = from[&end].iter().find(|&&j| !used[j]) else { break };
                used[j] = true;
                l.push(if key(ends[j][0]) == end { ends[j][1] } else { ends[j][0] });
            }
            whole &= key(l[0]) == key(l[l.len() - 1]);
            loops.push(l);
        }
        o.push((i, loops, whole));
    }
    o
}
