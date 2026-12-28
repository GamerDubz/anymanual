//! Lays the manual out on pages, and writes pages as PDF, SVG and PNG.

use crate::draw::{ARROW, INK, Item, NEW, OLD, Op, PAPER, SOFT, Solid, View, best_view, lay_down, picture, section};
use crate::fit::Turn;
use crate::json::quote;
use crate::load::{Part, V, add, cross, dot, mul, norm, sub};
use crate::plan::{Kind, Plan, Step, each, frame};
use crate::png;

pub const COLOURS: [[u8; 3]; 10] = [[28, 32, 36], [104, 112, 118], [255, 255, 255], [244, 244, 242], [230, 231, 229], [255, 222, 150], [250, 204, 112], [234, 180, 78], [200, 62, 30], [255, 255, 255]];

/// A4, in points.
pub const SIZE: [f32; 2] = [595.0, 842.0];
const EDGE: f32 = 42.0;

pub type Page = Vec<Op>;

/// Letters for kinds of parts: A to Z, then AA, AB.
pub fn letter(i: usize) -> String {
    let c = (b'A' + (i % 26) as u8) as char;
    if i < 26 { c.into() } else { letter(i / 26 - 1) + &c.to_string() }
}

/// Is it something to saw: straight on all sides?
pub fn sawn(k: &Kind) -> bool {
    k.full > 0.93 && !k.round && k.size[2] >= 2.0 && k.size[0] >= 60.0
}

fn mm(v: f32) -> String {
    let s = format!("{v:.1}");
    s.strip_suffix(".0").map_or(s.clone(), String::from)
}
fn size(k: &Kind) -> String {
    let [a, b, c] = k.size;
    if k.round && b == c {
        format!("{} mm long, {} mm across", mm(a), mm(b))
    } else if k.round {
        format!("{} mm across, {} mm thick", mm(a), mm(c))
    } else {
        format!("{} x {} x {} mm", mm(a), mm(b), mm(c))
    }
}
/// The name of a kind, unless the file only numbers its parts.
fn name(k: &Kind) -> String {
    let n: String = k.name.replace('_', " ").chars().take(34).collect();
    if n.chars().any(|c| c.is_alphabetic()) { n } else { String::new() }
}

fn put(o: &mut Page, x: f32, y: f32, size: f32, bold: bool, colour: u8, t: &str) {
    if !t.is_empty() {
        o.push(Op::Text([x, y], size, bold, colour, t.to_string()));
    }
}

/// Widths of the letters of Helvetica from space to ~, in thousandths.
const WIDE: [u16; 95] = [
    278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556, 556, 556, 556, 556, 556, 556, 556, 278, 278, 584, 584, 584, 556, 1015, 667, 667, 722, 722, 667, 611, 778, 722, 278, 500, 667, 556, 833, 722, 778, 667, 778, 722, 667, 611, 722, 667, 944,
    667, 667, 611, 278, 278, 278, 469, 556, 333, 556, 556, 500, 556, 556, 278, 556, 556, 222, 222, 500, 222, 833, 556, 556, 556, 556, 333, 500, 278, 556, 500, 722, 500, 500, 500, 334, 260, 334, 584,
];
fn width(t: &str, size: f32) -> f32 {
    t.chars().map(|c| *WIDE.get((c as usize).wrapping_sub(32)).unwrap_or(&600) as f32).sum::<f32>() * size / 1000.0
}
/// Cuts a text to a width.
fn fit(t: &str, size: f32, most: f32) -> String {
    if width(t, size) <= most {
        return t.into();
    }
    let mut s = t.to_string();
    while !s.is_empty() && width(&s, size) + size > most {
        s.pop();
    }
    s.trim_end().to_string() + "..."
}

/// The picture of a step: what is there, what comes, and arrows.
fn step_picture(solids: &[Solid], s: &Step, last: &mut View, at: [f32; 2], area: (f32, f32), o: &mut Page) {
    let around = |l: &[usize]| l.iter().fold([[f32::MAX; 3], [f32::MIN; 3]], |b, &i| { let s = &solids[i].bounds; [std::array::from_fn(|k| b[0][k].min(s[0][k])), std::array::from_fn(|k| b[1][k].max(s[1][k]))] });
    let every: Vec<usize> = s.on.iter().chain(s.put.iter().flat_map(|p| &p.0)).copied().collect();
    let all = around(&every);
    let big = dot(sub(all[1], all[0]), sub(all[1], all[0])).sqrt();
    let mut items: Vec<Item> = s.on.iter().map(|&part| Item { part, by: [0.0; 3], new: false, turn: None }).collect();
    let (mut arrows, mut curls) = (vec![], vec![]);
    for (n, (g, d)) in s.put.iter().enumerate() {
        let turn = s.close.as_ref().and_then(|c| c[n]);
        let b = around(g);
        let half = mul(sub(b[1], b[0]), 0.5);
        let long = (half[0] * d[0]).abs() + (half[1] * d[1]).abs() + (half[2] * d[2]).abs();
        // Far enough to see where it goes, near enough to see what it is.
        let by = (long * 2.0 * 1.15).clamp(big * 0.1, big * 0.34);
        items.extend(g.iter().map(|&part| Item { part, by: mul(*d, by), new: true, turn: turn.filter(|t| t.pitch == 0.0) }));
        if let Some(t) = turn {
            curls.push((t, b, mul(*d, by)));
        }
        // From the end that goes in first to where that end will be.
        let end = add(mul(add(b[0], b[1]), 0.5), mul(*d, -long));
        arrows.push((add(end, mul(*d, by)), end));
    }
    let ends: Vec<V> = arrows.iter().map(|a| a.1).collect();
    let v = best_view(solids, &items, &ends, *last);
    *last = v;
    let mut p = vec![];
    let see = picture(solids, &items, v, at, area, f32::MAX, &mut p);
    o.extend(p);
    for (a, b) in arrows {
        let (a, b) = (see(a), see(b));
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let len = dx.hypot(dy);
        if len < 4.0 {
            continue;
        }
        let (ux, uy) = (dx / len, dy / len);
        let h = (len * 0.3).min(7.0);
        let neck = [b[0] - ux * h, b[1] - uy * h];
        o.push(Op::Line(1.1, ARROW, true, vec![a, neck]));
        o.push(Op::Fill(ARROW, vec![vec![b, [neck[0] - uy * h * 0.42, neck[1] + ux * h * 0.42], [neck[0] + uy * h * 0.42, neck[1] - ux * h * 0.42]]]));
    }
    // An arc around the axis, the way it is turned in, on the side that is seen.
    for (t, b, by) in curls {
        let [x, y, _] = frame(t.axis);
        let c: [V; 8] = std::array::from_fn(|i| std::array::from_fn(|k| b[i >> k & 1][k]));
        let off = |v: &V| { let d = sub(*v, t.at); let d = sub(d, mul(t.axis, dot(d, t.axis))); dot(d, d).sqrt() };
        let r = c.iter().map(off).fold(0.0, f32::max) * 0.8;
        let up = c.iter().map(|v| dot(sub(*v, t.at), t.axis)).sum::<f32>() / 8.0;
        // Not so far that it goes round the back.
        let sweep = if t.pitch != 0.0 { 200.0 } else { t.degrees.abs().clamp(35.0, 200.0) } * -t.degrees.signum();
        let [_, _, eye] = v.axes();
        let from = dot(eye, y).atan2(dot(eye, x)).to_degrees() - sweep / 2.0;
        let l: Vec<[f32; 2]> = (0..=72).map(|i| { let (s, c) = (from + sweep * i as f32 / 72.0).to_radians().sin_cos(); see(add(add(add(t.at, mul(t.axis, up)), by), add(mul(x, r * c), mul(y, r * s)))) }).map(|p| [p[0].clamp(at[0], at[0] + area.0), p[1].clamp(at[1], at[1] + area.1)]).collect();
        let (a, b) = (l[68], l[72]);
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let len = dx.hypot(dy).max(1e-3);
        let (ux, uy, h) = (dx / len, dy / len, 7.0);
        o.push(Op::Line(1.4, ARROW, false, l[..=69].to_vec()));
        o.push(Op::Fill(ARROW, vec![vec![b, [b[0] - ux * h - uy * h * 0.45, b[1] - uy * h + ux * h * 0.45], [b[0] - ux * h + uy * h * 0.45, b[1] - uy * h - ux * h * 0.45]]]));
    }
}

/// Is a step worth a cut through it? Where parts turn, fit closely, or lock.
pub fn cut_open(s: &Step) -> bool {
    s.tight || s.close.is_some()
}

/// A cut through what a step puts on, in place, with how far it reaches in and how wide it is.
pub fn section_picture(parts: &[Part], solids: &[Solid], s: &Step, at: [f32; 2], area: (f32, f32), o: &mut Page) {
    let (g, d) = &s.put[0];
    let b = g.iter().fold([[f32::MAX; 3], [f32::MIN; 3]], |b, &i| { let s = &solids[i].bounds; [std::array::from_fn(|k| b[0][k].min(s[0][k])), std::array::from_fn(|k| b[1][k].max(s[1][k]))] });
    let turn = s.close.as_ref().and_then(|c| c[0]);
    let mid = turn.map_or(mul(add(b[0], b[1]), 0.5), |t| { let m = sub(mul(add(b[0], b[1]), 0.5), t.at); add(t.at, mul(t.axis, dot(m, t.axis))) });
    // The way in runs down the picture; the cut shows the wider side.
    let [p, q, _] = frame(*d);
    let half = mul(sub(b[1], b[0]), 0.5);
    let wide = |v: V| (half[0] * v[0]).abs() + (half[1] * v[1]).abs() + (half[2] * v[2]).abs();
    let across = if wide(p) >= wide(q) { p } else { q };
    let ax = [across, norm(cross(cross(across, *d), across))];
    let which: Vec<usize> = s.on.iter().chain(g).copied().collect();
    let cut = section(parts, &which, mid, ax);
    // As large as the new part, with some room to see what holds it.
    let (w, h) = (wide(ax[0]).max(1e-3), wide(ax[1]).max(1e-3));
    let k = ((area.0 - 34.0) / (w * 2.9)).min((area.1 - 34.0) / (h * 2.5));
    let m = [dot(mul(add(b[0], b[1]), 0.5), ax[0]), dot(mul(add(b[0], b[1]), 0.5), ax[1])];
    let c = [at[0] + (area.0 - 22.0) / 2.0, at[1] + (area.1 - 20.0) / 2.0];
    let to = |v: [f32; 2]| [c[0] + (v[0] - m[0]) * k, c[1] - (v[1] - m[1]) * k];
    let frame = [[at[0], at[1]], [at[0] + area.0 - 22.0, at[1] + area.1 - 20.0]];
    for (i, loops, whole) in &cut {
        let new = g.contains(i);
        let l: Vec<Vec<[f32; 2]>> = loops.iter().map(|l| clip(&l.iter().map(|v| to(*v)).collect::<Vec<_>>(), frame)).filter(|l| l.len() > 2).collect();
        if *whole && !l.is_empty() {
            o.push(Op::Fill(if new { NEW + 1 } else { OLD + 2 }, l.clone()));
        }
        o.extend(l.into_iter().map(|mut l| { l.push(l[0]); Op::Line(if new { 0.9 } else { 0.6 }, INK, false, l) }));
    }
    // How far in: the stretch that lies beside parts already there.
    let e = |i: usize| parts[i].tris.iter().flatten().fold([f32::MAX, f32::MIN], |r, v| [r[0].min(dot(*v, ax[1])), r[1].max(dot(*v, ax[1]))]);
    let near = |i: &&usize| (0..3).all(|k| solids[**i].bounds[0][k] <= b[1][k] && b[0][k] <= solids[**i].bounds[1][k]);
    let (lo, hi) = (m[1] - h, m[1] + h);
    let top = s.on.iter().filter(near).map(|&i| e(i)[1]).fold(f32::MIN, f32::max).min(hi);
    let bar = |o: &mut Page, a: [f32; 2], b: [f32; 2]| {
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let l = dx.hypot(dy).max(1e-3);
        let t = [-dy / l * 3.0, dx / l * 3.0];
        o.push(Op::Line(0.6, SOFT, false, vec![a, b]));
        [a, b].iter().for_each(|p| o.push(Op::Line(0.6, SOFT, false, vec![[p[0] - t[0], p[1] - t[1]], [p[0] + t[0], p[1] + t[1]]])));
    };
    let edge = at[0] + area.0 - 14.0;
    if top - lo > 0.05 {
        bar(o, [edge, to([0.0, top])[1]], [edge, to([0.0, lo])[1]]);
    }
    let low = at[1] + area.1 - 14.0;
    bar(o, [to([m[0] - w, 0.0])[0], low], [to([m[0] + w, 0.0])[0], low]);
    let mut said = vec![format!("{} mm wide", mm(w * 2.0))];
    if top - lo > 0.05 {
        said.push(format!("{} mm deep", mm(top - lo)));
    }
    if let Some(p) = s.play {
        said.push(if p < 0.05 { "no play".into() } else { format!("{p:.2} mm play") });
    }
    put(o, at[0], at[1] + area.1 - 1.0, 8.0, false, SOFT, &fit(&said.join(", "), 8.0, area.0));
}

/// The part of a closed line inside a box.
fn clip(l: &[[f32; 2]], b: [[f32; 2]; 2]) -> Vec<[f32; 2]> {
    let mut l = l.to_vec();
    if l.len() > 1 && l[0] == l[l.len() - 1] {
        l.pop();
    }
    for (k, side, sign) in [(0, b[0][0], 1.0), (0, b[1][0], -1.0), (1, b[0][1], 1.0), (1, b[1][1], -1.0)] {
        let mut o = vec![];
        for i in 0..l.len() {
            let (p, q) = (l[i], l[(i + 1) % l.len()]);
            let (u, v) = ((p[k] - side) * sign, (q[k] - side) * sign);
            if u >= 0.0 {
                o.push(p);
            }
            if (u >= 0.0) != (v >= 0.0) {
                let f = u / (u - v);
                o.push([p[0] + (q[0] - p[0]) * f, p[1] + (q[1] - p[1]) * f]);
            }
        }
        l = o;
    }
    l
}

/// What turns the screws or nuts of a step.
fn tool_of<'a>(s: &Step, plan: &'a Plan) -> Option<&'a str> {
    let new = |k: &&Kind| {
        s.put
            .iter()
            .any(|g| g.0.len() == 1 && k.parts.contains(&g.0[0]))
    };
    plan.kinds
        .iter()
        .filter(new)
        .find_map(|k| k.tool.as_deref())
}
/// Every tool once, keys first, small to large.
fn tools(plan: &Plan) -> Vec<&str> {
    let mut l: Vec<&str> = plan
        .kinds
        .iter()
        .filter_map(|k| k.tool.as_deref())
        .collect();
    let size = |t: &str| {
        t.split(' ')
            .next()
            .and_then(|n| n.parse::<f32>().ok())
            .unwrap_or(0.0)
    };
    l.sort_by(|a, b| {
        a.ends_with("wrench")
            .cmp(&b.ends_with("wrench"))
            .then(size(a).total_cmp(&size(b)))
    });
    l.dedup();
    l
}

/// What to do in a step, where the picture alone would leave a doubt.
pub fn say(s: &Step, plan: &Plan) -> String {
    let joint = s.joint.map(|j| format!(" This makes the joint {}.", plan.joints[j].name.replace('_', " "))).unwrap_or_default();
    let turn = |t: &Turn, d: V| {
        // Seen by whoever puts it on, who looks along the way in.
        let clock = if t.degrees * dot(t.axis, d) > 0.0 { "clockwise" } else { "counterclockwise" };
        let n = t.degrees.abs();
        if t.pitch != 0.0 { format!("Screw it in {clock}, about {} turns.", mm((n / 36.0).round() / 10.0)) } else { format!("Push it in, then turn it {n:.0} degrees {clock}.") }
    };
    let t = if s.tight {
        "These parts lock into each other: fit them together by hand.".into()
    } else if let Some(Some(t)) = s.close.as_ref().map(|c| c[0]) {
        turn(&t, s.put[0].1)
    } else if s.close.is_some() {
        "A close fit: push it straight in.".into()
    } else if s.put.iter().any(|g| g.0.len() > 1) {
        "Put the two assemblies together.".into()
    } else {
        String::new()
    };
    let tool = tool_of(s, plan)
        .map(|t| format!(" You need the {t}."))
        .unwrap_or_default();
    // Said once, where it begins.
    let before = plan
        .steps
        .iter()
        .position(|x| std::ptr::eq(x, s))
        .and_then(|k| k.checked_sub(1))
        .is_some_and(|k| plan.steps[k].falls);
    let hold = if s.falls && !before {
        " Hold it or lay it down: it does not stand by itself yet."
    } else {
        ""
    };
    (t + &joint + &tool + hold).trim().to_string()
}

pub struct Manual {
    pub pages: Vec<Page>,
    /// The picture of each step alone, `STEP` points large.
    pub steps: Vec<Page>,
    /// The finished thing alone.
    pub cover: Page,
}
pub const COVER: [f32; 2] = [511.0, 560.0];
pub const STEP: [f32; 2] = [511.0, 300.0];

pub fn manual(parts: &[Part], plan: &Plan, title: &str) -> Manual {
    let solids = each(parts, Solid::new);
    let n: usize = parts.len();
    let all: Vec<Item> = (0..n).map(|part| Item { part, by: [0.0; 3], new: false, turn: None }).collect();
    let front = View { turn: -35.0, tilt: 28.0 };
    let mut pages = vec![];

    // The cover.
    let inner = SIZE[0] - 2.0 * EDGE;
    let mut cover = vec![];
    let _ = picture(&solids, &all, front, [0.0; 2], (COVER[0], COVER[1]), f32::MAX, &mut cover);
    let mut p = shift(&cover, [EDGE, 170.0]);
    put(&mut p, EDGE, 86.0, 30.0, true, INK, &fit(title, 30.0, inner));
    let some = |n: usize, one: &str| format!("{n} {one}{}", if n == 1 { "" } else { "s" });
    put(
        &mut p,
        EDGE,
        110.0,
        12.0,
        false,
        SOFT,
        &format!("{}, {}", some(n, "part"), some(plan.steps.len(), "step")),
    );
    let need = tools(plan).join(", ");
    if !need.is_empty() {
        put(
            &mut p,
            EDGE,
            128.0,
            12.0,
            false,
            SOFT,
            &fit(&format!("You need: {need}"), 12.0, inner),
        );
    }
    pages.push(p);

    // The parts, three to a row.
    let (across, cell) = (3, [inner / 3.0, 150.0]);
    let down = ((SIZE[1] - 2.0 * EDGE - 40.0) / cell[1]) as usize;
    let thumbs: Vec<Page> = each(&plan.kinds, |k| {
        let s = [Solid::new(&lay_down(&parts[k.parts[0]]))];
        let mut o = vec![];
        let _ = picture(&s, &[Item { part: 0, by: [0.0; 3], new: false, turn: None }], View { turn: -30.0, tilt: 32.0 }, [0.0; 2], (cell[0] - 24.0, 88.0), f32::MAX, &mut o);
        o
    });
    for (c, chunk) in plan.kinds.chunks(across * down).enumerate() {
        let mut p = vec![];
        put(&mut p, EDGE, EDGE + 18.0, 18.0, true, INK, "Parts");
        for (i, k) in chunk.iter().enumerate() {
            let at = [EDGE + (i % across) as f32 * cell[0], EDGE + 40.0 + (i / across) as f32 * cell[1]];
            let id = c * across * down + i;
            p.extend(shift(&thumbs[id], at));
            let head = format!("{}  {}x", letter(id), k.parts.len());
            put(&mut p, at[0], at[1] + 104.0, 12.0, true, INK, &head);
            put(&mut p, at[0] + width(&head, 12.0) * 1.06 + 8.0, at[1] + 104.0, 10.0, false, INK, &fit(&name(k), 10.0, cell[0] - 34.0 - width(&head, 12.0)));
            put(&mut p, at[0], at[1] + 118.0, 9.0, false, SOFT, &fit(&size(k), 9.0, cell[0] - 10.0));
        }
        pages.push(p);
    }

    // The cut list, sorted by thickness, so that each kind of wood is together.
    let mut cuts: Vec<(usize, &Kind)> = plan.kinds.iter().enumerate().filter(|k| sawn(k.1)).collect();
    if cuts.len() > 1 {
        // Under the parts, where there is room.
        let rows = plan.kinds.len().div_ceil(across);
        let below = EDGE + 40.0 + ((rows - 1) % down + 1) as f32 * cell[1];
        let room = below + 90.0 + cuts.len() as f32 * 19.0 < SIZE[1] - EDGE;
        let top = if room { below + 10.0 } else { EDGE };        cuts.sort_by(|a, b| b.1.size[2].total_cmp(&a.1.size[2]).then(b.1.size[1].total_cmp(&a.1.size[1])).then(b.1.size[0].total_cmp(&a.1.size[0])));
        let cols = [EDGE, EDGE + 50.0, EDGE + 110.0, EDGE + 200.0, EDGE + 290.0, EDGE + 370.0];
        for chunk in cuts.chunks(36) {
            let mut p = if room { pages.pop().unwrap() } else { vec![] };
            put(&mut p, EDGE, top + 18.0, 18.0, true, INK, "Cut list");
            for (x, t) in cols.iter().zip(["Part", "Pieces", "Thickness", "Width", "Length", "Name"]) {
                put(&mut p, *x, top + 46.0, 9.0, false, SOFT, t);
            }
            for (i, (id, k)) in chunk.iter().enumerate() {
                let y = top + 66.0 + i as f32 * 19.0;
                p.push(Op::Line(0.4, SOFT, false, vec![[EDGE, y - 13.5], [SIZE[0] - EDGE, y - 13.5]]));
                let row = [letter(*id), k.parts.len().to_string(), mm(k.size[2]), mm(k.size[1]), mm(k.size[0]), fit(&name(k), 11.0, SIZE[0] - EDGE - cols[5])];
                for (c, (x, t)) in cols.iter().zip(row).enumerate() {
                    put(&mut p, *x, y, 11.0, c == 0, INK, &t);
                }
            }
            put(&mut p, EDGE, top + 72.0 + chunk.len() as f32 * 19.0, 9.0, false, SOFT, "All sizes in mm.");
            pages.push(p);
        }
    }

    // The steps, two to a page. Each view depends on the one before, so views are chosen first to last.
    let mut kind = vec![0; n];
    plan.kinds.iter().enumerate().for_each(|(k, v)| v.parts.iter().for_each(|&i| kind[i] = k));
    // Runs of steps are drawn at once; each run starts from the usual view.
    let runs: Vec<&[Step]> = plan.steps.chunks(plan.steps.len().div_ceil(8).max(4)).collect();
    let steps: Vec<Page> = each(&runs, |r| {
        let mut last = front;
        r.iter().map(|s| {
            let mut o = vec![];
            let side = if cut_open(s) { 170.0 } else { 0.0 };
            step_picture(&solids, s, &mut last, [0.0; 2], (STEP[0] - side, STEP[1]), &mut o);
            if side > 0.0 {
                section_picture(parts, &solids, s, [STEP[0] - side + 12.0, 60.0], (side - 12.0, 190.0), &mut o);
            }
            o
        }).collect::<Vec<_>>()
    }).into_iter().flatten().collect();
    let half = (SIZE[1] - 2.0 * EDGE) / 2.0;
    for (c, two) in steps.chunks(2).enumerate() {
        let mut p = vec![];
        for (i, s) in two.iter().enumerate() {
            let (id, y) = (c * 2 + i, EDGE + i as f32 * half);
            let step = &plan.steps[id];
            if i > 0 {
                p.push(Op::Line(0.5, SOFT, false, vec![[EDGE, y - 4.0], [SIZE[0] - EDGE, y - 4.0]]));
            }
            p.extend(shift(s, [EDGE, y + 62.0]));
            put(&mut p, EDGE, y + 32.0, 30.0, true, INK, &(id + 1).to_string());
            // What is needed: a small picture and a count for each kind.
            let mut need: Vec<(usize, usize)> = vec![];
            let first = if step.on.len() == 1 { &step.on[..] } else { &[] };
            let loose = step.put.iter().filter(|g| g.0.len() == 1).flat_map(|g| &g.0);
            for &q in first.iter().chain(loose) {
                match need.iter_mut().find(|x| x.0 == kind[q]) {
                    Some(x) => x.1 += 1,
                    None => need.push((kind[q], 1)),
                }
            }
            let mut x = SIZE[0] - EDGE - need.len() as f32 * 96.0;
            for (k, n) in need {
                p.extend(shrink(&thumbs[k], [x, y + 4.0], 0.32));
                put(&mut p, x + 52.0, y + 24.0, 12.0, true, INK, &format!("{}  {n}x", letter(k)));
                x += 96.0;
            }
            put(&mut p, EDGE, y + 52.0, 9.0, false, SOFT, &fit(&say(step, plan), 9.0, inner));
        }
        if two.len() == 1 {
            // The finished thing fills the empty half.
            let k = STEP[1] / 560.0;
            p.push(Op::Line(0.5, SOFT, false, vec![[EDGE, EDGE + half - 4.0], [SIZE[0] - EDGE, EDGE + half - 4.0]]));
            p.extend(shrink(&cover, [EDGE + inner * (1.0 - k) / 2.0, EDGE + half + 40.0], k));
        }
        pages.push(p);
    }
    let count = pages.len();
    for (i, p) in pages.iter_mut().enumerate().skip(1) {
        let t = format!("{} / {count}", i + 1);
        put(p, SIZE[0] - EDGE - width(&t, 8.0), SIZE[1] - 20.0, 8.0, false, SOFT, &t);
    }
    Manual { pages, steps, cover }
}

fn moved(p: &[Op], f: impl Fn([f32; 2]) -> [f32; 2], k: f32) -> Page {
    let go = |l: &Vec<[f32; 2]>| l.iter().map(|&v| f(v)).collect::<Vec<_>>();
    p.iter()
        .map(|o| match o {
            Op::Fill(c, l) => Op::Fill(*c, l.iter().map(go).collect()),
            Op::Line(w, c, d, l) => Op::Line(w * k, *c, *d, go(l)),
            Op::Text(a, s, b, c, t) => Op::Text(f(*a), s * k, *b, *c, t.clone()),
        })
        .collect()
}
fn shift(p: &[Op], by: [f32; 2]) -> Page {
    moved(p, |v| [v[0] + by[0], v[1] + by[1]], 1.0)
}
fn shrink(p: &[Op], by: [f32; 2], k: f32) -> Page {
    moved(p, |v| [v[0] * k + by[0], v[1] * k + by[1]], k.max(0.6))
}

/// A number as short as it goes: a hundredth of a point is finer than any printer.
fn num(o: &mut String, v: f32) {
    let n = (v * 100.0).round() as i64;
    if n < 0 {
        o.push('-');
    }
    let n = n.unsigned_abs();
    *o += &(n / 100).to_string();
    if !n.is_multiple_of(100) {
        *o += format!(".{:02}", n % 100).trim_end_matches('0');
    }
}

pub fn svg(p: &Page, size: [f32; 2]) -> String {
    let mut o = format!("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {} {}\" font-family=\"Helvetica,Arial,sans-serif\" stroke-linejoin=\"round\" stroke-linecap=\"round\">", size[0], size[1]);
    let hex = |c: u8| { let [r, g, b] = COLOURS[c as usize]; format!("#{r:02x}{g:02x}{b:02x}") };
    let path = |o: &mut String, l: &[[f32; 2]], close: bool| {
        for (i, v) in l.iter().enumerate() {
            o.push(if i == 0 { 'M' } else { 'L' });
            num(o, v[0]);
            o.push(' ');
            num(o, v[1]);
        }
        if close {
            o.push('Z');
        }
    };
    for op in p {
        match op {
            Op::Fill(c, loops) => {
                o += &format!("<path fill=\"{}\" fill-rule=\"evenodd\" d=\"", hex(*c));
                loops.iter().for_each(|l| path(&mut o, l, true));
                o += "\"/>";
            }
            Op::Line(w, c, dash, l) => {
                let closed = l.len() > 2 && l[0] == l[l.len() - 1];
                o += &format!("<path fill=\"none\" stroke=\"{}\" stroke-width=\"{w}\"{} d=\"", hex(*c), if *dash { " stroke-dasharray=\"3 3\"" } else { "" });
                path(&mut o, if closed { &l[1..] } else { l }, closed);
                o += "\"/>";
            }
            Op::Text(a, s, b, c, t) => {
                let t = t.replace('&', "&amp;").replace('<', "&lt;");
                o += &format!("<text x=\"{:.1}\" y=\"{:.1}\" font-size=\"{s}\" fill=\"{}\"{}>{t}</text>", a[0], a[1], hex(*c), if *b { " font-weight=\"700\"" } else { "" });
            }
        }
    }
    o + "</svg>"
}

pub fn pdf(pages: &[Page], title: &str) -> Vec<u8> {
    let mut o = b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n".to_vec();
    let mut at = vec![];
    let mut obj = |o: &mut Vec<u8>, body: &[u8]| {
        at.push(o.len());
        o.extend(format!("{} 0 obj\n", at.len()).bytes());
        o.extend(body);
        o.extend(b"\nendobj\n");
    };
    let ascii = |t: &str| t.chars().map(|c| if matches!(c, '(' | ')' | '\\') { format!("\\{c}") } else if (' '..='~').contains(&c) { c.into() } else if ('\u{A0}'..='\u{FF}').contains(&c) { format!("\\{:03o}", c as u32) } else { "?".into() }).collect::<String>();
    // Objects: 1 catalogue, 2 page list, 3 and 4 fonts, 5 title, then a page and its content each.
    let kids: Vec<_> = (0..pages.len()).map(|i| format!("{} 0 R", 6 + i * 2)).collect();
    obj(&mut o, b"<</Type/Catalog/Pages 2 0 R>>");
    obj(&mut o, format!("<</Type/Pages/Kids[{}]/Count {}>>", kids.join(" "), pages.len()).as_bytes());
    for f in ["Helvetica", "Helvetica-Bold"] {
        obj(&mut o, format!("<</Type/Font/Subtype/Type1/BaseFont/{f}/Encoding/WinAnsiEncoding>>").as_bytes());
    }
    obj(&mut o, format!("<</Title({})/Producer(anymanual)>>", ascii(title)).as_bytes());
    let texts = each(pages, |p| {
        let mut t = String::from("1 j 1 J\n");
        let (mut fill, mut ink, mut wide, mut dashed) = (99u8, 99u8, 0f32, false);
        let rgb = |c: u8| COLOURS[c as usize].map(|v| format!("{:.3}", v as f32 / 255.0)).join(" ");
        let path = |t: &mut String, l: &[[f32; 2]]| {
            for (i, v) in l.iter().enumerate() {
                num(t, v[0]);
                t.push(' ');
                num(t, SIZE[1] - v[1]);
                *t += if i == 0 { " m " } else { " l " };
            }
        };
        for op in p {
            let c = match op {
                Op::Fill(c, _) | Op::Text(_, _, _, c, _) => c,
                Op::Line(..) => &fill,
            };
            if *c != fill {
                fill = *c;
                t += &format!("{} rg\n", rgb(fill));
            }
            match op {
                Op::Fill(_, loops) => {
                    for l in loops {
                        path(&mut t, l);
                        t += "h ";
                    }
                    t += "f*\n";
                }
                Op::Line(w, c, dash, l) => {
                    if *c != ink {
                        ink = *c;
                        t += &format!("{} RG\n", rgb(ink));
                    }
                    if *w != wide {
                        wide = *w;
                        t += &format!("{w} w\n");
                    }
                    if *dash != dashed {
                        dashed = *dash;
                        t += if dashed { "[3 3] 0 d\n" } else { "[] 0 d\n" };
                    }
                    let closed = l.len() > 2 && l[0] == l[l.len() - 1];
                    path(&mut t, if closed { &l[1..] } else { l });
                    t += if closed { "s\n" } else { "S\n" };
                }
                Op::Text(a, s, b, _, x) => t += &format!("BT /F{} {s} Tf {:.1} {:.1} Td ({}) Tj ET\n", 1 + *b as u8, a[0], SIZE[1] - a[1], ascii(x)),
            }
        }
        png::zlib(t.as_bytes())
    });
    for (i, t) in texts.iter().enumerate() {
        obj(&mut o, format!("<</Type/Page/Parent 2 0 R/MediaBox[0 0 {} {}]/Resources<</Font<</F1 3 0 R/F2 4 0 R>>>>/Contents {} 0 R>>", SIZE[0], SIZE[1], 7 + i * 2).as_bytes());
        let mut b = format!("<</Length {}/Filter/FlateDecode>>stream\n", t.len()).into_bytes();
        b.extend(t);
        b.extend(b"\nendstream");
        obj(&mut o, &b);
    }
    let start = o.len();
    o.extend(format!("xref\n0 {}\n0000000000 65535 f \n", at.len() + 1).bytes());
    at.iter().for_each(|a| o.extend(format!("{a:010} 00000 n \n").bytes()));
    o.extend(format!("trailer\n<</Size {}/Root 1 0 R/Info 5 0 R>>\nstartxref\n{start}\n%%EOF\n", at.len() + 1).bytes());
    o
}

/// A picture without its text, `k` pixels to a point.
pub fn png(p: &Page, size: [f32; 2], k: f32) -> Vec<u8> {
    let (w, h) = ((size[0] * k) as usize, (size[1] * k) as usize);
    let mut px = vec![PAPER; w * h];
    let mut fill = |loops: &[Vec<[f32; 2]>], c: u8| {
        let (lo, hi) = loops.iter().flatten().fold((f32::MAX, f32::MIN), |b, v| (b.0.min(v[1]), b.1.max(v[1])));
        let mut xs = vec![];
        for y in (lo * k).max(0.0) as usize..((hi * k).max(0.0) as usize + 1).min(h) {
            let py = (y as f32 + 0.5) / k;
            xs.clear();
            for l in loops {
                for i in 0..l.len() {
                    let (a, b) = (l[i], l[(i + 1) % l.len()]);
                    if (a[1] > py) != (b[1] > py) {
                        xs.push((a[0] + (py - a[1]) / (b[1] - a[1]) * (b[0] - a[0])) * k);
                    }
                }
            }
            xs.sort_by(f32::total_cmp);
            for s in xs.as_chunks::<2>().0 {
                let (a, b) = ((s[0] - 0.5).ceil().max(0.0) as usize, ((s[1] + 0.5).floor().max(0.0) as usize).min(w));
                if a < b {
                    px[y * w + a..y * w + b].fill(c);
                }
            }
        }
    };
    for o in p {
        match o {
            Op::Fill(c, l) => fill(l, *c),
            Op::Line(wide, c, dash, l) => {
                let r = (wide / 2.0).max(0.55 / k);
                for s in l.windows(2) {
                    let (dx, dy) = (s[1][0] - s[0][0], s[1][1] - s[0][1]);
                    let len = dx.hypot(dy).max(1e-6);
                    let (ux, uy) = (dx / len, dy / len);
                    let bit = |a: f32, b: f32| {
                        let p = |t: f32, q: f32| [s[0][0] + ux * t - uy * q, s[0][1] + uy * t + ux * q];
                        [vec![p(a - r, r), p(b + r, r), p(b + r, -r), p(a - r, -r)]]
                    };
                    if *dash {
                        (0..(len / 6.0).ceil() as usize).for_each(|i| fill(&bit(i as f32 * 6.0, (i as f32 * 6.0 + 3.0).min(len)), *c));
                    } else {
                        fill(&bit(0.0, len), *c);
                    }
                }
            }
            Op::Text(..) => {}
        }
    }
    png::write(w, h, &px, &COLOURS)
}

pub fn html(m: &Manual, title: &str) -> String {
    let t = title.replace('&', "&amp;").replace('<', "&lt;");
    let mut o = format!("<!doctype html><html lang=\"en\"><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>{t}</title><style>@page{{size:A4;margin:0}}body{{margin:0;background:#e9e9e6}}svg{{display:block;width:min(100%,820px);margin:0 auto 16px;background:#fff}}@media print{{body{{background:#fff}}svg{{width:100vw;margin:0;break-after:page}}}}</style>");
    m.pages.iter().for_each(|p| o += &svg(p, SIZE));
    o + "</html>"
}

/// The cut list as a table for spreadsheets.
pub fn csv(plan: &Plan) -> String {
    let mut o = String::from("part,pieces,thickness_mm,width_mm,length_mm,name\n");
    for (i, k) in plan.kinds.iter().enumerate().filter(|k| sawn(k.1)) {
        // A name that begins like a formula would run in a spreadsheet.
        let n = k.name.replace('"', "\"\"");
        let guard = if n.starts_with(['=', '+', '-', '@']) { "'" } else { "" };
        o += &format!("{},{},{},{},{},\"{guard}{n}\"\n", letter(i), k.parts.len(), mm(k.size[2]), mm(k.size[1]), mm(k.size[0]));
    }
    o
}

/// The plan as JSON.
pub fn json(plan: &Plan) -> String {
    let mut kind = std::collections::HashMap::new();
    plan.kinds.iter().enumerate().for_each(|(k, v)| v.parts.iter().for_each(|&i| { kind.insert(i, k); }));
    let list = |l: &[usize]| l.iter().map(|i| i.to_string()).collect::<Vec<_>>().join(",");
    let kinds: Vec<_> = plan.kinds.iter().enumerate().map(|(i, k)| format!(r#"{{"id":"{}","name":{},"count":{},"size_mm":[{:.1},{:.1},{:.1}],"round":{},"cut":{},"parts":[{}]}}"#, letter(i), quote(&k.name), k.parts.len(), k.size[0], k.size[1], k.size[2], k.round, sawn(k), list(&k.parts))).collect();
    let v = |v: V| { let r = v.map(|c| (c * 100.0).round() / 100.0 + 0.0); format!("[{:.2},{:.2},{:.2}]", r[0], r[1], r[2]) };
    let steps: Vec<_> = plan
        .steps
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let put: Vec<_> = s.put.iter().enumerate().map(|(n, (g, d))| {
                // Pushed in first, then turned: the other way round from coming off.
                let turn = s.close.as_ref().and_then(|c| c[n]).map(|t| format!(r#","turn":{{"at":{},"axis":{},"degrees":{:.0},"pitch_mm":{}}}"#, v(t.at), v(t.axis), 0.0 - t.degrees, t.pitch)).unwrap_or_default();
                format!(r#"{{"parts":[{}],"kinds":[{}],"push":[{:.2},{:.2},{:.2}]{turn}}}"#, list(g), g.iter().map(|i| format!("\"{}\"", letter(kind[i]))).collect::<Vec<_>>().join(","), 0.0 - d[0], 0.0 - d[1], 0.0 - d[2])
            }).collect();
            let mut more = String::new();
            if s.close.is_some() {
                more += ",\"close_fit\":true";
            }
            if let Some(p) = s.play {
                more += &format!(",\"play_mm\":{p:.2}");
            }
            if let Some(j) = s.joint {
                more += &format!(",\"joint\":{}", quote(&plan.joints[j].name));
            }
            if s.falls {
                more += ",\"stands\":false";
            }
            if let Some(t) = tool_of(s, plan) {
                more += &format!(",\"tool\":{}", quote(t));
            }
            if !s.shut.is_empty() {
                more += &format!(
                    ",\"shut_off_by\":[{}]",
                    s.shut
                        .iter()
                        .map(|(i, k)| format!(r#"{{"part":{i},"step":{}}}"#, k + 1))
                        .collect::<Vec<_>>()
                        .join(",")
                );
            }
            if !say(s, plan).is_empty() {
                more += &format!(",\"say\":{}", quote(&say(s, plan)));
            }
            format!(r#"{{"step":{},"onto":[{}],"put":[{}],"by_hand":{}{more}}}"#, i + 1, list(&s.on), put.join(","), s.tight)
        })
        .collect();
    let mut more = String::new();
    if !plan.joints.is_empty() {
        let l: Vec<_> = plan.joints.iter().map(|j| {
            let axis = j.axis.map_or("null".into(), v);
            let range = j.range.map_or("null".into(), |r| format!("[{:.1},{:.1}]", r[0] + 0.0, r[1] + 0.0));
            format!(r#"{{"name":{},"kind":{},"child":[{}],"on":[{}],"at":{},"axis":{axis},"range":{range}}}"#, quote(&j.name), quote(&j.kind), list(&j.child), list(&j.on), v(j.at))
        }).collect();
        more += &format!(",\"joints\":[{}]", l.join(","));
    }
    let tools = tools(plan);
    if !tools.is_empty() {
        more += &format!(
            ",\"tools\":[{}]",
            tools.iter().map(|t| quote(t)).collect::<Vec<_>>().join(",")
        );
    }
    if !plan.broken.is_empty() {
        more += &format!(",\"rules_not_kept\":[{}]", plan.broken.iter().map(|b| quote(b)).collect::<Vec<_>>().join(","));
    }
    format!(r#"{{"parts":{},"kinds":[{}],"steps":[{}]{more}}}"#, plan.kinds.iter().map(|k| k.parts.len()).sum::<usize>(), kinds.join(","), steps.join(","))
}
