//! Reads 3D files into parts: STL, OBJ, 3MF, GLB and glTF.

use crate::json::Json;
use crate::rules::Joint;
use crate::zip;
use std::collections::HashMap;

pub type V = [f32; 3];
pub type Tri = [V; 3];

/// One solid piece, where it belongs in the finished thing, in mm with z up.
#[derive(Clone, Debug, Default)]
pub struct Part {
    pub name: String,
    pub tris: Vec<Tri>,
}

pub fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
pub fn add(a: V, b: V) -> V {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
pub fn mul(a: V, k: f32) -> V {
    a.map(|v| v * k)
}
pub fn dot(a: V, b: V) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub fn cross(a: V, b: V) -> V {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
pub fn norm(a: V) -> V {
    mul(a, 1.0 / dot(a, a).sqrt().max(1e-20))
}

/// A turn and a move: three columns and an origin.
type M = [V; 4];
const SAME: M = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [0.0; 3]];
fn turn(m: &M, v: V) -> V {
    add(add(mul(m[0], v[0]), mul(m[1], v[1])), mul(m[2], v[2]))
}
fn put(m: &M, v: V) -> V {
    add(turn(m, v), m[3])
}
fn both(a: &M, b: &M) -> M {
    [turn(a, b[0]), turn(a, b[1]), turn(a, b[2]), put(a, b[3])]
}
fn place(m: &M, tris: &[Tri]) -> Vec<Tri> {
    // A mirrored copy would be inside out.
    let flip = dot(cross(m[0], m[1]), m[2]) < 0.0;
    tris.iter().map(|t| t.map(|v| put(m, v))).map(|t| if flip { [t[0], t[2], t[1]] } else { t }).collect()
}

/// How to read a file that does not say it itself.
#[derive(Clone, Copy, Default)]
pub struct How {
    /// mm in one unit of the file.
    pub unit: Option<f32>,
    /// Which axis points up: 1 is y, 2 is z.
    pub up: Option<usize>,
}

/// Reads the parts of a model. `other` fetches a file that this one names.
pub fn load(d: &[u8], how: How, other: &dyn Fn(&str) -> Option<Vec<u8>>) -> Result<Vec<Part>, String> {
    load_all(d, how, other).map(|x| x.0)
}

/// Reads the parts and the joints that the file names. Joints are read from glTF, as sand3d writes them.
pub fn load_all(d: &[u8], how: How, other: &dyn Fn(&str) -> Option<Vec<u8>>) -> Result<(Vec<Part>, Vec<Joint>), String> {
    let mut joints = vec![];
    // The unit and the axis each kind of file uses.
    let (mut parts, unit, up) = if d.starts_with(b"PK") {
        three_mf(d)?
    } else if d.starts_with(b"glTF") {
        glb(d, other, &mut joints)?
    } else if d.trim_ascii_start().starts_with(b"{") {
        (gltf(d, vec![], other, &mut joints)?, 1000.0, 1)
    } else if d.starts_with(b"ISO-10303") {
        return Err("this is a STEP file: export it as 3MF, GLB or OBJ from your CAD program, which keeps the parts apart".into());
    } else if let Some(p) = stl(d) {
        (p, 1.0, 2)
    } else {
        (obj(d)?, 1.0, 2)
    };
    let mut n = 0;
    let at: Vec<Option<usize>> = parts.iter().map(|p| (!p.tris.is_empty()).then(|| { n += 1; n - 1 })).collect();
    for j in &mut joints {
        for l in [&mut j.child, &mut j.on] {
            *l = l.iter().filter_map(|&i| at[i]).collect();
        }
    }
    joints.retain(|j| !j.child.is_empty() && !j.on.is_empty());
    parts.retain(|p| !p.tris.is_empty());
    // One lump may hold many pieces that do not hang together.
    if parts.len() == 1 {
        let p = parts.pop().unwrap();
        parts = split(p);
    }
    if parts.is_empty() {
        return Err("no surfaces found: is this an STL, OBJ, 3MF, GLB or glTF file?".into());
    }
    if parts.iter().flat_map(|p| &p.tris).flatten().flatten().any(|v| !v.is_finite() || v.abs() > 1e9) {
        return Err("the file has corners that are not numbers or are far too large".into());
    }
    let (unit, up) = (how.unit.unwrap_or(unit), how.up.unwrap_or(up));
    let stand = |v: V| if up == 1 { [v[0], -v[2], v[1]] } else { v };
    for v in parts.iter_mut().flat_map(|p| &mut p.tris).flatten().chain(joints.iter_mut().map(|j| &mut j.at)) {
        *v = mul(stand(*v), unit);
    }
    // Stand it on the floor.
    let low = parts.iter().flat_map(|p| &p.tris).flatten().fold(f32::MAX, |a, v| a.min(v[2]));
    parts.iter_mut().flat_map(|p| &mut p.tris).flatten().chain(joints.iter_mut().map(|j| &mut j.at)).for_each(|v| v[2] -= low);
    for j in &mut joints {
        j.axis = j.axis.map(|a| norm(stand(a)));
        if j.kind == "prismatic" {
            j.range = j.range.map(|r| r.map(|v| v * unit));
        }
    }
    Ok((parts, joints))
}

fn stl(d: &[u8]) -> Option<Vec<Part>> {
    let n = u32::from_le_bytes(d.get(80..84)?.try_into().ok()?) as usize;
    if n > 0 && n.checked_mul(50)?.checked_add(84)? <= d.len() {
        let f = |b: &[u8]| f32::from_le_bytes(b.try_into().unwrap());
        let tris = d[84..84 + n * 50].as_chunks::<50>().0.iter().map(|c| std::array::from_fn(|i| std::array::from_fn(|k| f(&c[12 + i * 12 + k * 4..][..4])))).collect();
        return Some(vec![Part { name: String::new(), tris }]);
    }
    let t = std::str::from_utf8(d).ok()?;
    if !t.trim_start().starts_with("solid") {
        return None;
    }
    let (mut parts, mut now) = (vec![], vec![]);
    for l in t.lines() {
        let l = l.trim_start();
        if let Some(name) = l.strip_prefix("solid") {
            parts.push(Part { name: name.trim().to_string(), tris: vec![] });
        } else if let Some(v) = l.strip_prefix("vertex") {
            now.push(three(v)?);
            if now.len() == 3 {
                parts.last_mut()?.tris.push([now[0], now[1], now[2]]);
                now.clear();
            }
        } else if l.starts_with("endloop") {
            now.clear();
        }
    }
    Some(parts)
}

fn three(s: &str) -> Option<V> {
    let mut i = s.split_ascii_whitespace().map(|v| v.parse().ok());
    Some([i.next()??, i.next()??, i.next()??])
}

fn obj(d: &[u8]) -> Result<Vec<Part>, String> {
    let t = String::from_utf8_lossy(d);
    let (mut v, mut parts): (Vec<V>, Vec<Part>) = (vec![], vec![Part::default()]);
    // Groups are parts only where the file has no objects.
    let objects = t.lines().any(|l| l.starts_with("o "));
    for (n, l) in t.lines().enumerate() {
        let (k, rest) = l.trim().split_once([' ', '\t']).unwrap_or((l, ""));
        match k {
            "v" => v.push(three(rest).ok_or(format!("line {}: a corner needs three numbers", n + 1))?),
            "o" | "g" if (k == "o") == objects => {
                let name = rest.trim();
                // Some programs come back to a group; two objects of one name are two parts.
                match parts.iter().position(|p| !objects && p.name == name && !p.tris.is_empty()) {
                    Some(i) => {
                        let p = parts.remove(i);
                        parts.push(p);
                    }
                    None => parts.push(Part { name: name.into(), tris: vec![] }),
                }
            }
            "f" => {
                let mut f = vec![];
                for c in rest.split_ascii_whitespace() {
                    let i: i64 = c.split('/').next().unwrap_or("").parse().unwrap_or(0);
                    let i = if i < 0 { v.len() as i64 + i } else { i - 1 };
                    f.push(*usize::try_from(i).ok().and_then(|i| v.get(i)).ok_or(format!("line {}: a face names a corner that is not there", n + 1))?);
                }
                let p = parts.last_mut().unwrap();
                for i in 2..f.len() {
                    p.tris.push([f[0], f[i - 1], f[i]]);
                }
            }
            _ => {}
        }
    }
    Ok(parts)
}

/// The tags of an XML text: name, attributes, and whether it closes.
fn tags(t: &str) -> impl Iterator<Item = (&str, &str)> {
    t.split('<').skip(1).filter_map(|s| {
        let s = &s[..s.find('>')?];
        let n = s.find(|c: char| c.is_ascii_whitespace()).unwrap_or(s.len());
        Some((s[..n].trim_end_matches('/'), &s[n..]))
    })
}
fn attr<'a>(s: &'a str, k: &str) -> Option<&'a str> {
    let mut from = 0;
    loop {
        let i = from + s[from..].find(k)?;
        let rest = &s[i + k.len()..];
        let own = s[..i].ends_with(|c: char| c.is_ascii_whitespace());
        if let (true, Some(v)) = (own, rest.trim_start().strip_prefix('=')) {
            let v = v.trim_start();
            let q = v.chars().next().filter(|c| matches!(c, '"' | '\''))?;
            return v[1..].split(q).next();
        }
        from = i + k.len();
    }
}
fn plain(s: &str) -> String {
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&")
}

#[derive(Default)]
struct Object {
    name: String,
    tris: Vec<Tri>,
    /// Others it is made of: file, number, place.
    of: Vec<(String, String, M)>,
}

fn three_mf(d: &[u8]) -> Result<(Vec<Part>, f32, usize), String> {
    let get = |path: &str| zip::find(d, |n| n.trim_start_matches('/').eq_ignore_ascii_case(path.trim_start_matches('/')));
    let root = "3D/3dmodel.model";
    let main = get(root).or_else(|| zip::find(d, |n| n.ends_with(".model"))).ok_or("this ZIP holds no 3D model")?;
    let main = String::from_utf8_lossy(&main).into_owned();
    let place = |s: &str| {
        let Some(t) = attr(s, "transform") else { return SAME };
        let v: Vec<f32> = t.split_ascii_whitespace().filter_map(|v| v.parse().ok()).collect();
        if v.len() == 12 { std::array::from_fn(|i| [v[i * 3], v[i * 3 + 1], v[i * 3 + 2]]) } else { SAME }
    };
    let (mut all, mut items, mut unit) = (HashMap::new(), vec![], 1.0);
    let (mut todo, mut seen) = (vec![(root.to_string(), main)], vec![root.to_string()]);
    while let Some((path, text)) = todo.pop() {
        let (mut id, mut o, mut v): (String, Object, Vec<V>) = Default::default();
        for (name, a) in tags(&text) {
            let n = |k| attr(a, k).and_then(|v| v.trim().parse::<f32>().ok()).unwrap_or(f32::NAN);
            let c = |k| attr(a, k).and_then(|v| v.trim().parse::<usize>().ok()).and_then(|i| v.get(i).copied());
            let file = || attr(a, "p:path").map_or(path.clone(), |p| p.trim_start_matches('/').to_string());
            match name.rsplit(':').next().unwrap_or(name) {
                "model" if path == root => {
                    unit = match attr(a, "unit") {
                        Some("micron") => 0.001,
                        Some("centimeter") => 10.0,
                        Some("inch") => 25.4,
                        Some("foot") => 304.8,
                        Some("meter") => 1000.0,
                        _ => 1.0,
                    }
                }
                "object" => {
                    id = attr(a, "id").unwrap_or("").into();
                    o = Object { name: plain(attr(a, "name").unwrap_or("")), ..Default::default() };
                    v.clear();
                }
                "vertex" => v.push([n("x"), n("y"), n("z")]),
                "triangle" => o.tris.push([c("v1"), c("v2"), c("v3")].map(|v| v.unwrap_or([f32::NAN; 3]))),
                "component" => o.of.push((file(), attr(a, "objectid").unwrap_or("").into(), place(a))),
                "/object" => drop(all.insert((path.clone(), std::mem::take(&mut id)), std::mem::take(&mut o))),
                "item" if attr(a, "printable") != Some("0") => items.push((file(), attr(a, "objectid").unwrap_or("").to_string(), place(a))),
                _ => {}
            }
            if matches!(name, "component" | "item") && !seen.contains(&file()) {
                seen.push(file());
                if let Some(t) = get(&file()) {
                    todo.push((file(), String::from_utf8_lossy(&t).into_owned()));
                }
            }
        }
    }
    let mut parts = vec![];
    fn build(all: &HashMap<(String, String), Object>, (file, id, m): &(String, String, M), name: &str, deep: usize, parts: &mut Vec<Part>) {
        let Some(o) = all.get(&(file.clone(), id.clone())).filter(|_| deep < 16 && parts.len() < 100_000) else { return };
        let name = if o.name.is_empty() { name } else { &o.name };
        if !o.tris.is_empty() {
            parts.push(Part { name: name.into(), tris: self::place(m, &o.tris) });
        }
        for (f, i, k) in &o.of {
            build(all, &(f.clone(), i.clone(), both(m, k)), name, deep + 1, parts);
        }
    }
    items.iter().for_each(|i| build(&all, i, "", 0, &mut parts));
    Ok((parts, unit, 2))
}

fn glb(d: &[u8], other: &dyn Fn(&str) -> Option<Vec<u8>>, joints: &mut Vec<Joint>) -> Result<(Vec<Part>, f32, usize), String> {
    let (mut at, mut json, mut bin) = (12, &[][..], vec![]);
    while let Some(h) = d.get(at..at + 8) {
        let n = u32::from_le_bytes(h[..4].try_into().unwrap()) as usize;
        let body = d.get(at + 8..at + 8 + n).ok_or("the GLB file is cut short")?;
        match &h[4..] {
            b"JSON" => json = body,
            b"BIN\0" if bin.is_empty() => bin = body.to_vec(),
            _ => {}
        }
        at += 8 + n;
    }
    Ok((gltf(json, bin, other, joints)?, 1000.0, 1))
}

fn gltf(json: &[u8], bin: Vec<u8>, other: &dyn Fn(&str) -> Option<Vec<u8>>, joints: &mut Vec<Joint>) -> Result<Vec<Part>, String> {
    let j = std::str::from_utf8(json).ok().and_then(|t| Json::parse(t.trim_end_matches(['\0', ' ']))).ok_or("the glTF file is damaged")?;
    if let Some(x) = j.get("extensionsRequired").list().iter().filter_map(|x| x.str()).find(|x| x.contains("draco") || x.contains("meshopt")) {
        return Err(format!("this file is compressed with {x}: export it without compression"));
    }
    let mut bufs = vec![];
    for b in j.get("buffers").list() {
        bufs.push(match b.get("uri").str() {
            None => bin.clone(),
            Some(u) if u.starts_with("data:") => base64(u.split_once(',').map_or("", |x| x.1)),
            Some(u) => other(u).ok_or(format!("the file needs {u}, which is not next to it"))?,
        });
    }
    let int = |v: &Json| v.num().map(|n| n as usize);
    // The numbers of an accessor, `w` to an entry.
    let read = |i: &Json, w: usize| -> Option<Vec<f64>> {
        let a = j.get("accessors").list().get(int(i)?)?;
        let v = j.get("bufferViews").list().get(int(a.get("bufferView"))?)?;
        let b = bufs.get(int(v.get("buffer"))?)?;
        let kind = int(a.get("componentType"))?;
        let size = match kind {
            5120 | 5121 => 1,
            5122 | 5123 => 2,
            _ => 4,
        };
        let step = int(v.get("byteStride")).unwrap_or(size * w);
        let from = int(v.get("byteOffset")).unwrap_or(0) + int(a.get("byteOffset")).unwrap_or(0);
        let whole = *a.get("normalized") == Json::Bool(true);
        let mut o = vec![];
        for i in 0..int(a.get("count"))? {
            for k in 0..w {
                let c = b.get(from + i * step + k * size..)?.get(..size)?;
                o.push(match kind {
                    5126 => f32::from_le_bytes(c.try_into().unwrap()) as f64,
                    5125 => u32::from_le_bytes(c.try_into().unwrap()) as f64,
                    5123 => u16::from_le_bytes(c.try_into().unwrap()) as f64 / if whole { 65535.0 } else { 1.0 },
                    5122 => i16::from_le_bytes(c.try_into().unwrap()) as f64 / if whole { 32767.0 } else { 1.0 },
                    5121 => c[0] as f64 / if whole { 255.0 } else { 1.0 },
                    _ => c[0] as i8 as f64 / if whole { 127.0 } else { 1.0 },
                });
            }
        }
        Some(o)
    };
    let mut meshes = vec![];
    for m in j.get("meshes").list() {
        let mut tris = vec![];
        for p in m.get("primitives").list() {
            if !matches!(int(p.get("mode")), None | Some(4)) {
                continue;
            }
            let v = read(p.get("attributes").get("POSITION"), 3).ok_or("the glTF file has a shape without readable corners")?;
            let at = |i: usize| v.get(i * 3..i * 3 + 3).map_or([f32::NAN; 3], |c| [c[0] as f32, c[1] as f32, c[2] as f32]);
            let idx: Vec<usize> = match read(p.get("indices"), 1) {
                Some(i) => i.iter().map(|&i| i as usize).collect(),
                None => (0..v.len() / 3).collect(),
            };
            tris.extend(idx.as_chunks::<3>().0.iter().map(|c| [at(c[0]), at(c[1]), at(c[2])]));
        }
        meshes.push(tris);
    }
    let nodes = j.get("nodes").list();
    let mut child = vec![false; nodes.len()];
    let kids = |n: &Json| n.get("children").list().iter().filter_map(int).filter(|&c| c < nodes.len()).collect::<Vec<_>>();
    nodes.iter().flat_map(kids).for_each(|c| child[c] = true);
    let scene = j.get("scenes").list().get(int(j.get("scene")).unwrap_or(0));
    let roots: Vec<usize> = match scene {
        Some(s) => s.get("nodes").list().iter().filter_map(int).filter(|&n| n < nodes.len()).collect(),
        None => (0..nodes.len()).filter(|&i| !child[i]).collect(),
    };
    let mut todo: Vec<_> = roots.into_iter().rev().map(|n| (n, SAME, 0)).collect();
    let (mut parts, mut from, mut places) = (vec![], vec![], HashMap::new());
    while let Some((i, m, deep)) = todo.pop() {
        let n = &nodes[i];
        let f = |k: &str| n.get(k).list().iter().map(|v| v.num().unwrap_or(0.0) as f32).collect::<Vec<_>>();
        let (t, r, s, x) = (f("translation"), f("rotation"), f("scale"), f("matrix"));
        let own: M = if x.len() == 16 {
            std::array::from_fn(|c| [x[c * 4], x[c * 4 + 1], x[c * 4 + 2]])
        } else {
            let (x, y, z, w) = if r.len() == 4 { (r[0], r[1], r[2], r[3]) } else { (0.0, 0.0, 0.0, 1.0) };
            let s = if s.len() == 3 { s } else { vec![1.0; 3] };
            [
                mul([1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y + z * w), 2.0 * (x * z - y * w)], s[0]),
                mul([2.0 * (x * y - z * w), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z + x * w)], s[1]),
                mul([2.0 * (x * z + y * w), 2.0 * (y * z - x * w), 1.0 - 2.0 * (x * x + y * y)], s[2]),
                if t.len() == 3 { [t[0], t[1], t[2]] } else { [0.0; 3] },
            ]
        };
        let m = both(&m, &own);
        places.insert(i, m);
        if let Some(k) = int(n.get("mesh")) {
            from.push(i);
            let name = n.get("name").str().or(j.get("meshes").list().get(k).and_then(|m| m.get("name").str())).unwrap_or("");
            parts.push(Part { name: name.into(), tris: place(&m, meshes.get(k).ok_or("the glTF file names a shape that is not there")?) });
        }
        if deep < 64 && todo.len() < 1 << 20 {
            todo.extend(kids(n).into_iter().rev().map(|c| (c, m, deep + 1)));
        }
    }
    // A joint is a node of its own: what hangs under it moves on what it hangs on.
    let joint = |i: usize| Some(nodes[i].get("extras").get("s3d_joint")).filter(|j| **j != Json::Null);
    if (0..nodes.len()).any(|i| joint(i).is_some()) {
        let mut up = vec![None; nodes.len()];
        nodes.iter().enumerate().for_each(|(i, n)| kids(n).into_iter().for_each(|c| up[c] = Some(i)));
        // The nodes above one, itself first. Files may be damaged, so not for ever.
        let above = |i: usize| std::iter::successors(Some(i), |&i| up[i]).take(65).collect::<Vec<_>>();
        for (i, node) in nodes.iter().enumerate() {
            let (Some(j), Some(m)) = (joint(i), places.get(&i)) else { continue };
            let Some(on) = above(i).into_iter().skip(1).find(|&k| joint(k).is_none()) else { continue };
            let under = |k: usize, stop: bool| (0..from.len()).filter(|&p| { let a = above(from[p]); a.iter().position(|&x| x == k).is_some_and(|n| !stop || a[..n].iter().all(|&x| joint(x).is_none())) }).collect::<Vec<_>>();
            let axis: Vec<f32> = j.get("axis").list().iter().filter_map(|v| v.num()).map(|v| v as f32).collect();
            let axis = <V>::try_from(axis).ok().map(|a| turn(m, a)).filter(|a| dot(*a, *a) > 1e-20 && a.iter().all(|v| v.is_finite()));
            let kind = j.get("type").str().unwrap_or("free").to_string();
            let turns = matches!(kind.as_str(), "revolute" | "continuous");
            let range = j.get("lower").num().zip(j.get("upper").num()).map(|(a, b)| [a as f32, b as f32].map(|v| if turns { v.to_degrees() } else { v }));
            let name = j.get("name").str().or(node.get("name").str()).unwrap_or("joint").to_string();
            if m[3].iter().all(|v| v.is_finite()) && !(axis.is_none() && turns) {
                joints.push(Joint { name, kind, child: under(i, false), on: under(on, true), at: m[3], axis, range });
            }
        }
    }
    Ok(parts)
}

fn base64(s: &str) -> Vec<u8> {
    let (mut o, mut hold, mut n) = (vec![], 0u32, 0);
    for c in s.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => continue,
        };
        hold = hold << 6 | v as u32;
        n += 6;
        if n >= 8 {
            n -= 8;
            o.push((hold >> n) as u8);
        }
    }
    o
}

pub fn root(p: &mut [u32], mut i: u32) -> u32 {
    while p[i as usize] != i {
        p[i as usize] = p[p[i as usize] as usize];
        i = p[i as usize];
    }
    i
}

/// A number for each corner, the same for corners at the same place.
pub fn weld(tris: &[Tri]) -> Vec<[u32; 3]> {
    let mut ids = HashMap::new();
    tris.iter().map(|t| t.map(|v| { let n = ids.len() as u32; *ids.entry(v.map(|c| (c + 0.0).to_bits())).or_insert(n) })).collect()
}

/// Which triangles meet at each edge: pairs that run along it in opposite ways.
#[allow(clippy::type_complexity)]
pub fn pairs(w: &[[u32; 3]]) -> (Vec<(u32, u32)>, Vec<(u32, u8)>) {
    let mut e: Vec<(u64, u32, u8)> = vec![];
    for (i, t) in w.iter().enumerate() {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            if a != b {
                e.push(((a.min(b) as u64) << 32 | a.max(b) as u64, i as u32, k as u8 | ((a > b) as u8 * 4)));
            }
        }
    }
    e.sort_unstable();
    let (mut two, mut one) = (vec![], vec![]);
    for g in e.chunk_by(|a, b| a.0 == b.0) {
        // Where pieces touch along an edge more than two meet. Files hold one piece after another, so neighbours in the file belong together.
        let mut open: Vec<(u32, u8)> = vec![];
        for &(_, t, k) in g {
            match open.iter().rposition(|o| (o.1 ^ k) & 4 != 0) {
                Some(i) => two.push((open.remove(i).0, t)),
                None => open.push((t, k)),
            }
        }
        one.extend(open.iter().map(|o| (o.0, o.1 & 3)));
    }
    (two, one)
}

/// Takes a lump apart into the pieces that hang together.
fn split(p: Part) -> Vec<Part> {
    let w = weld(&p.tris);
    let mut parent: Vec<u32> = (0..p.tris.len() as u32).collect();
    for (a, b) in pairs(&w).0 {
        let (a, b) = (root(&mut parent, a), root(&mut parent, b));
        parent[a.max(b) as usize] = a.min(b);
    }
    let mut at = HashMap::new();
    let mut parts: Vec<Part> = vec![];
    for (i, t) in p.tris.iter().enumerate() {
        let n = *at.entry(root(&mut parent, i as u32)).or_insert_with(|| {
            parts.push(Part { name: p.name.clone(), tris: vec![] });
            parts.len() - 1
        });
        parts[n].tris.push(*t);
    }
    // A hollow inside a piece is a skin turned inside out: it goes with the piece around it.
    let vol = |p: &Part| p.tris.iter().map(|t| dot(t[0], cross(t[1], t[2])) as f64).sum::<f64>();
    let whole = vol(&p).signum();
    let (mut solid, hollow): (Vec<_>, Vec<_>) = parts.into_iter().partition(|p| vol(p) * whole >= 0.0);
    for h in hollow {
        let b = bounds(&h.tris);
        let around = solid.iter_mut().filter(|s| { let a = bounds(&s.tris); (0..3).all(|k| a[0][k] <= b[0][k] && a[1][k] >= b[1][k]) }).min_by(|x, y| { let s = |p: &Part| { let b = bounds(&p.tris); let d = sub(b[1], b[0]); d[0] * d[1] * d[2] }; s(x).total_cmp(&s(y)) });
        match around {
            Some(s) => s.tris.extend(h.tris),
            None => solid.push(h),
        }
    }
    // Crumbs are leftovers of a bad export.
    let all = bounds(&p.tris);
    let size = |b: [V; 2]| dot(sub(b[1], b[0]), sub(b[1], b[0])).sqrt();
    solid.retain(|s| size(bounds(&s.tris)) > size(all) * 1e-3 && s.tris.len() > 1);
    solid
}

pub fn bounds(t: &[Tri]) -> [V; 2] {
    t.iter().flatten().fold([[f32::MAX; 3], [f32::MIN; 3]], |b, v| [std::array::from_fn(|k| b[0][k].min(v[k])), std::array::from_fn(|k| b[1][k].max(v[k]))])
}

/// The directions faces look in, with the area of each, largest first.
pub fn faces(tris: &mut dyn Iterator<Item = &Tri>) -> Vec<(V, f32)> {
    let mut o: Vec<(V, f32)> = vec![];
    for t in tris {
        let c = cross(sub(t[1], t[0]), sub(t[2], t[0]));
        let a = dot(c, c).sqrt();
        if a <= 0.0 {
            continue;
        }
        let n = mul(c, 1.0 / a);
        match o.iter().position(|x| dot(x.0, n).abs() > 0.9998) {
            Some(i) => o[i].1 += a,
            None if o.len() < 256 => o.push((n, a)),
            None => {}
        }
    }
    o.sort_by(|a, b| b.1.total_cmp(&a.1));
    o
}

/// The box that a part fits in, along its own faces: length, width and thickness, and the way each runs.
pub fn own_box(t: &[Tri]) -> (V, [V; 3]) {
    let f = faces(&mut t.iter());
    let mut best = (f32::MAX, [0f32; 3], [[0f32; 3]; 3]);
    for (i, a) in f.iter().take(6).enumerate() {
        for b in f.iter().take(24).skip(i + 1).filter(|b| dot(a.0, b.0).abs() < 0.02).take(6).map(|b| b.0).chain([if a.0[2].abs() < 0.9 { [0.0, 0.0, 1.0] } else { [1.0, 0.0, 0.0] }]) {
            let y = norm(sub(b, mul(a.0, dot(a.0, b))));
            let ax = [a.0, y, cross(a.0, y)];
            let d = ax.map(|x| { let (l, h) = t.iter().flatten().fold((f32::MAX, f32::MIN), |r, v| (r.0.min(dot(*v, x)), r.1.max(dot(*v, x)))); h - l });
            let v = d[0] * d[1] * d[2];
            // Of boxes equally good the first, which lies on the largest faces.
            if v < best.0 * 0.999 {
                let mut o = [0, 1, 2];
                o.sort_by(|&a, &b| d[b].total_cmp(&d[a]));
                best = (v, o.map(|i| d[i]), o.map(|i| ax[i]));
            }
        }
    }
    (best.1, best.2)
}

/// The three ways of `own_box`, right-handed.
pub fn frame_of(t: &[Tri]) -> [V; 3] {
    let [a, b, _] = own_box(t).1;
    [a, b, cross(a, b)]
}
