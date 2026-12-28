//! Things built from blocks and rods whose right order is known, every file format, and damaged files.

use anymanual::load::{How, Part, Tri, V, load};
use anymanual::plan::{Plan, plan};
use anymanual::{Options, page, read};

fn block(name: &str, at: V, size: V) -> Part {
    let c = |i: usize| -> V { std::array::from_fn(|k| at[k] + if i >> k & 1 == 1 { size[k] } else { 0.0 }) };
    let quad = [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]];
    Part { name: name.into(), tris: quad.iter().flat_map(|q| [[c(q[0]), c(q[1]), c(q[2])], [c(q[0]), c(q[2]), c(q[3])]]).collect() }
}
fn rod(name: &str, at: V, r: f32, h: f32, axis: usize) -> Part {
    let n = 24;
    let p = |i: usize, z: f32| -> V {
        let t = i as f32 / n as f32 * std::f32::consts::TAU;
        let q = [r * t.cos(), r * t.sin(), z];
        std::array::from_fn(|k| at[k] + q[(k + 2 - axis + 3) % 3])
    };
    let (lo, hi) = (at, std::array::from_fn(|k| at[k] + if k == axis { h } else { 0.0 }));
    let tris = (0..n).flat_map(|i| [[p(i, 0.0), p(i + 1, 0.0), p(i + 1, h)], [p(i, 0.0), p(i + 1, h), p(i, h)], [lo, p(i + 1, 0.0), p(i, 0.0)], [hi, p(i, h), p(i + 1, h)]]).collect::<Vec<Tri>>();
    Part { name: name.into(), tris }
}

fn table() -> Vec<Part> {
    let mut p = vec![block("Top", [0.0, 0.0, 400.0], [800.0, 500.0, 20.0])];
    for (i, (x, y)) in [(20.0, 20.0), (740.0, 20.0), (20.0, 440.0), (740.0, 440.0)].into_iter().enumerate() {
        p.push(block(&format!("Leg.{i:03}"), [x, y, 0.0], [40.0, 40.0, 400.0]));
    }
    p
}

/// Two sides, a bottom, two shelves held by dowels, and a back.
fn shelf() -> Vec<Part> {
    let mut p = vec![block("Side", [0.0, 0.0, 0.0], [18.0, 300.0, 900.0]), block("Side", [582.0, 0.0, 0.0], [18.0, 300.0, 900.0])];
    for z in [50.0, 400.0, 860.0] {
        p.push(block("Shelf", [18.0, 0.0, z], [564.0, 300.0, 18.0]));
        for (x, y) in [(8.0, 60.0), (8.0, 240.0), (568.0, 60.0), (568.0, 240.0)] {
            p.push(rod("Dowel", [x, y, z + 9.0], 4.0, 24.0, 0));
        }
    }
    p.push(block("Back", [0.0, 300.0, 0.0], [600.0, 4.0, 900.0]));
    p
}

/// What must hold for every plan: all parts used once, nothing put on what is not there, everything ends up together.
fn sound(parts: &[Part], p: &Plan) {
    let mut kinds: Vec<usize> = p.kinds.iter().flat_map(|k| k.parts.clone()).collect();
    kinds.sort();
    assert_eq!(kinds, (0..parts.len()).collect::<Vec<_>>(), "each part is of one kind");
    // Heaps of parts that are together so far.
    let mut heap: Vec<usize> = (0..parts.len()).collect();
    for (i, s) in p.steps.iter().enumerate() {
        assert!(!s.on.is_empty() && !s.put.is_empty(), "step {} puts something on something", i + 1);
        let onto = heap[s.on[0]];
        let mut now: Vec<usize> = (0..parts.len()).filter(|&q| heap[q] == onto).collect();
        let mut on = s.on.clone();
        on.sort();
        assert_eq!(now, on, "step {} starts from what was built", i + 1);
        for (g, d) in &s.put {
            let mut g = g.clone();
            g.sort();
            assert_eq!((0..parts.len()).filter(|&q| heap[q] == heap[g[0]]).collect::<Vec<_>>(), g, "step {} adds a whole group", i + 1);
            assert!((d.iter().map(|v| v * v).sum::<f32>() - 1.0).abs() < 0.01, "direction {d:?}");
            now.extend(&g);
        }
        now.iter().for_each(|&q| heap[q] = onto);
    }
    assert!(heap.iter().all(|&h| h == heap[0]), "everything is together at the end");
}
fn made(parts: &[Part]) -> Plan {
    let p = plan(parts, 8);
    sound(parts, &p);
    p
}
/// The names put on in each step.
fn order(parts: &[Part], p: &Plan) -> Vec<Vec<String>> {
    p.steps.iter().map(|s| { let mut n: Vec<_> = s.put.iter().flat_map(|g| &g.0).map(|&i| parts[i].name.split('.').next().unwrap().to_string()).collect(); n.sort(); n.dedup(); n }).collect()
}
fn step_of(p: &Plan, i: usize) -> usize {
    p.steps.iter().position(|s| s.put.iter().any(|g| g.0.contains(&i))).map_or(0, |s| s + 1)
}

#[test]
fn table_is_one_step() {
    let t = table();
    let p = made(&t);
    assert_eq!(p.kinds.iter().map(|k| k.parts.len()).collect::<Vec<_>>(), [1, 4]);
    assert_eq!(p.steps.len(), 1);
    assert!(p.steps[0].put.iter().all(|g| g.1 == [0.0, 0.0, -1.0]), "legs come off downwards");
    assert_eq!(p.kinds[1].size.map(f32::round), [400.0, 40.0, 40.0]);
}

#[test]
fn shelf_order() {
    let s = shelf();
    let p = made(&s);
    assert_eq!(order(&s, &p), [["Dowel"], ["Shelf"], ["Dowel"], ["Side"], ["Back"]]);
    assert!(p.kinds.iter().any(|k| k.round && k.parts.len() == 12 && k.size.map(f32::round) == [24.0, 8.0, 8.0]));
}

#[test]
fn a_lid_closes_last() {
    // A ball in a box: the lid can only go on after it.
    let p = vec![
        block("Floor", [0.0, 0.0, 0.0], [100.0, 100.0, 5.0]),
        block("Wall", [0.0, 0.0, 5.0], [100.0, 5.0, 60.0]),
        block("Wall", [0.0, 95.0, 5.0], [100.0, 5.0, 60.0]),
        block("End", [0.0, 5.0, 5.0], [5.0, 90.0, 60.0]),
        block("End", [95.0, 5.0, 5.0], [5.0, 90.0, 60.0]),
        block("Inside", [40.0, 40.0, 5.0], [20.0, 20.0, 20.0]),
        block("Lid", [0.0, 0.0, 65.0], [100.0, 100.0, 5.0]),
    ];
    let q = made(&p);
    assert!(q.steps.iter().all(|s| !s.tight));
    // Whatever goes on last, the inside is in before the box is closed.
    let shut = (0..7).filter(|&i| i != 5).map(|i| step_of(&q, i)).max().unwrap();
    assert!(step_of(&q, 5) < shut, "{:?}", order(&p, &q));
}

#[test]
fn a_bolt_goes_in_after_what_it_holds() {
    // Two plates with a bolt through both, its head on top.
    let mut bolt = rod("Bolt", [40.0, 40.0, 2.0], 3.0, 18.0, 2);
    bolt.tris.extend(rod("", [40.0, 40.0, 20.0], 6.0, 4.0, 2).tris);
    let p = vec![block("Low", [0.0; 3], [80.0, 80.0, 10.0]), block("High", [0.0, 0.0, 10.0], [80.0, 80.0, 10.0]), bolt];
    let q = made(&p);
    assert_eq!(order(&p, &q).last().unwrap(), &["Bolt"], "{:?}", order(&p, &q));
    assert_eq!(q.steps.last().unwrap().put[0].1, [0.0, 0.0, 1.0], "it comes out upwards");
}

#[test]
fn mirrored_parts_are_not_the_same() {
    // An L with a stub on one side, and its mirror image.
    let l = |x: f32, k: f32| {
        let mut t = vec![];
        for (at, size) in [([0.0, 0.0, 0.0], [10.0, 60.0, 10.0]), ([10.0, 0.0, 0.0], [30.0, 10.0, 10.0]), ([0.0, 50.0, 10.0], [10.0, 10.0, 20.0])] {
            t.extend(block("", at, size).tris.iter().map(|q| { let mut q = q.map(|v| [x + k * v[0], v[1], v[2]]); if k < 0.0 { q.swap(1, 2) } q }));
        }
        Part { name: "L".into(), tris: t }
    };
    assert_eq!(plan(&[l(0.0, 1.0), l(100.0, 1.0)], 8).kinds.len(), 1);
    assert_eq!(plan(&[l(0.0, 1.0), l(100.0, -1.0)], 8).kinds.len(), 2);
}

#[test]
fn turned_parts_are_the_same() {
    let a = block("A", [0.0; 3], [100.0, 40.0, 7.0]);
    let (s, c) = 0.7f32.sin_cos();
    let b = Part { name: "B".into(), tris: a.tris.iter().map(|t| t.map(|v| [v[0] * c - v[1] * s + 200.0, v[0] * s + v[1] * c, v[2]])).collect() };
    let p = plan(&[a, b], 8);
    assert_eq!(p.kinds.len(), 1);
    assert_eq!(p.kinds[0].size.map(f32::round), [100.0, 40.0, 7.0]);
}

#[test]
fn many_alike_are_split() {
    let mut p = vec![block("Board", [0.0; 3], [400.0, 100.0, 10.0])];
    (0..20).for_each(|i| p.push(rod(&format!("Peg.{i}"), [15.0 + 19.0 * i as f32, 50.0, 10.0], 5.0, 30.0, 2)));
    let q = plan(&p, 8);
    sound(&p, &q);
    assert!(q.steps.iter().all(|s| s.put.len() <= 8) && q.steps.len() == 3, "{}", q.steps.len());
}

/// Every format gives the same parts, sizes and place.
fn same(name: &str, data: &[u8], how: How, names: bool) {
    let want = table();
    let got = load(data, how, &|_| None).unwrap_or_else(|e| panic!("{name}: {e}"));
    assert_eq!(got.len(), want.len(), "{name}");
    let b = anymanual::load::bounds(&got.iter().flat_map(|p| p.tris.clone()).collect::<Vec<_>>());
    let size: Vec<_> = (0..3).map(|k| (b[1][k] - b[0][k]).round()).collect();
    assert_eq!(size, [800.0, 500.0, 420.0], "{name}");
    assert!(b[0][2].abs() < 0.01, "{name} stands on the floor");
    if names {
        assert_eq!(got.iter().map(|p| &p.name).collect::<Vec<_>>(), want.iter().map(|p| &p.name).collect::<Vec<_>>(), "{name}");
    }
    assert_eq!(made(&got).steps.len(), 1, "{name}");
}
fn stl_file(p: &[Part]) -> Vec<u8> {
    let t: Vec<&Tri> = p.iter().flat_map(|p| &p.tris).collect();
    let mut o = vec![0; 80];
    o.extend((t.len() as u32).to_le_bytes());
    for t in t {
        o.extend([0; 12]);
        t.iter().flatten().for_each(|v| o.extend(v.to_le_bytes()));
        o.extend([0; 2]);
    }
    o
}
fn stl_text(p: &[Part]) -> Vec<u8> {
    let mut o = String::from("solid x\n");
    for t in p.iter().flat_map(|p| &p.tris) {
        o += "facet normal 0 0 0\nouter loop\n";
        t.iter().for_each(|v| o += &format!("vertex {} {} {}\n", v[0], v[1], v[2]));
        o += "endloop\nendfacet\n";
    }
    (o + "endsolid x\n").into()
}
fn obj_file(p: &[Part]) -> Vec<u8> {
    let (mut o, mut n) = (String::new(), 1);
    for p in p {
        o += &format!("o {}\n", p.name);
        for t in &p.tris {
            t.iter().for_each(|v| o += &format!("v {} {} {}\n", v[0], v[1], v[2]));
            o += &format!("f {}/1/1 {}//2 {}\n", n, n + 1, n + 2);
            n += 3;
        }
    }
    o.into()
}
fn model_xml(p: &[Part]) -> String {
    let (mut o, mut items) = (String::from("<?xml version=\"1.0\"?><model unit=\"centimeter\"><resources>"), String::new());
    for (i, p) in p.iter().enumerate() {
        o += &format!("<object id=\"{}\" name=\"{}\" type=\"model\"><mesh><vertices>", i + 1, p.name);
        p.tris.iter().flatten().for_each(|v| o += &format!("<vertex x=\"{}\" y=\"{}\" z=\"{}\"/>", v[0] / 10.0, v[1] / 10.0, v[2] / 10.0));
        o += "</vertices><triangles>";
        (0..p.tris.len()).for_each(|i| o += &format!("<triangle v1=\"{}\" v2=\"{}\" v3=\"{}\"/>", i * 3, i * 3 + 1, i * 3 + 2));
        o += "</triangles></mesh></object>";
        items += &format!("<item objectid=\"{}\"/>", i + 1);
    }
    o + "</resources><build>" + &items + "</build></model>"
}
/// An archive with one stored file; `big` writes it as ZIP64.
fn zip_file(name: &str, d: &[u8], big: bool) -> Vec<u8> {
    let (four, eight) = (|n: usize| (n as u32).to_le_bytes(), |n: usize| (n as u64).to_le_bytes());
    let (size, no) = (four(if big { u32::MAX as usize } else { d.len() }), [0xFFu8; 4]);
    let mut o = b"PK\x03\x04\x14\0\0\0\0\0\0\0\0\0\0\0\0\0".to_vec();
    o.extend([four(d.len()), four(d.len())].concat());
    o.extend([name.len() as u8, 0, 0, 0]);
    o.extend(name.bytes());
    o.extend(d);
    let dir = o.len();
    o.extend(b"PK\x01\x02\x14\0\x14\0\0\0\0\0\0\0\0\0\0\0\0\0");
    o.extend([size, size].concat());
    o.extend([name.len() as u8, 0, if big { 28 } else { 0 }, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    o.extend(if big { no } else { [0; 4] });
    o.extend(name.bytes());
    if big {
        o.extend([1, 0, 24, 0]);
        o.extend([eight(d.len()), eight(d.len()), eight(0)].concat());
    }
    let (end, len) = (o.len(), o.len() - dir);
    if big {
        o.extend(b"PK\x06\x06");
        o.extend(eight(44));
        o.extend([45, 0, 45, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        o.extend([eight(1), eight(1), eight(len), eight(dir)].concat());
        o.extend(b"PK\x06\x07\0\0\0\0");
        o.extend(eight(end));
        o.extend([1, 0, 0, 0]);
    }
    o.extend(b"PK\x05\x06\0\0\0\0\x01\0\x01\0");
    o.extend([four(len), if big { no } else { four(dir) }].concat());
    o.extend([0, 0]);
    o
}
/// Binary glTF in metres, y up, each part a node with a mesh.
fn glb_file(p: &[Part]) -> Vec<u8> {
    let mut bin: Vec<u8> = vec![];
    let (mut nodes, mut meshes, mut views, mut acc) = (vec![], vec![], vec![], vec![]);
    for (i, p) in p.iter().enumerate() {
        views.push(format!(r#"{{"buffer":0,"byteOffset":{},"byteLength":{}}}"#, bin.len(), p.tris.len() * 36));
        p.tris.iter().flatten().for_each(|v| [v[0], v[2], -v[1]].iter().for_each(|c| bin.extend((c / 1000.0).to_le_bytes())));
        acc.push(format!(r#"{{"bufferView":{i},"componentType":5126,"count":{},"type":"VEC3"}}"#, p.tris.len() * 3));
        meshes.push(format!(r#"{{"primitives":[{{"attributes":{{"POSITION":{i}}}}}]}}"#));
        nodes.push(format!(r#"{{"name":"{}","mesh":{i}}}"#, p.name));
    }
    let list: Vec<_> = (0..p.len()).map(|i| i.to_string()).collect();
    let mut j = format!(r#"{{"asset":{{"version":"2.0"}},"scene":0,"scenes":[{{"nodes":[{}]}}],"nodes":[{}],"meshes":[{}],"bufferViews":[{}],"accessors":[{}],"buffers":[{{"byteLength":{}}}]}}"#, list.join(","), nodes.join(","), meshes.join(","), views.join(","), acc.join(","), bin.len());
    while j.len() % 4 > 0 {
        j.push(' ');
    }
    let mut o = b"glTF\x02\0\0\0".to_vec();
    o.extend(((28 + j.len() + bin.len()) as u32).to_le_bytes());
    o.extend((j.len() as u32).to_le_bytes());
    o.extend(b"JSON");
    o.extend(j.bytes());
    o.extend((bin.len() as u32).to_le_bytes());
    o.extend(b"BIN\0");
    o.extend(bin);
    o
}

#[test]
fn every_format() {
    // Legs that touch the top at corners only of their own: apart as pieces, so a plain STL can be split.
    let t = table();
    let as_is = How::default();
    same("binary stl", &stl_file(&t), as_is, false);
    same("text stl", &stl_text(&t), as_is, false);
    same("obj", &obj_file(&t), as_is, true);
    same("3mf", &zip_file("3D/3dmodel.model", model_xml(&t).as_bytes(), false), as_is, true);
    same("zip64 3mf", &zip_file("3D/3dmodel.model", model_xml(&t).as_bytes(), true), as_is, true);
    same("glb", &glb_file(&t), as_is, true);
    // The same table drawn in inches, lying on its side.
    let mut inch = t;
    inch.iter_mut().flat_map(|p| &mut p.tris).flatten().for_each(|v| *v = [v[0] / 25.4, v[2] / 25.4, -v[1] / 25.4]);
    same("inches, y up", &obj_file(&inch), How { unit: Some(25.4), up: Some(1) }, true);
}

#[test]
fn plain_errors() {
    let err = |d: &[u8]| read(d, Options::default(), &|_| None).err().unwrap();
    assert!(err(&obj_file(&[block("One", [0.0; 3], [9.0; 3])])).contains("single piece"));
    assert!(err(b"ISO-10303-21;\nHEADER;").to_lowercase().contains("step"));
    for d in [&b""[..], b"hello", b"PK\x03\x04", b"glTF", b"solid nothing"] {
        assert!(!err(d).is_empty());
    }
}

fn text(p: &page::Page) -> String {
    p.iter().filter_map(|o| if let anymanual::draw::Op::Text(.., t) = o { Some(t.as_str()) } else { None }).collect::<Vec<_>>().join("|")
}

#[test]
fn pages() {
    let s = shelf();
    let p = made(&s);
    let m = page::manual(&s, &p, "A (very) \\ odd <name> & \u{e9}\u{4e2d}");
    assert_eq!(m.steps.len(), 5);
    let all: Vec<String> = m.pages.iter().map(text).collect();
    assert!(all[1].contains("Cut list") && all[1].contains("|564|") && all[1].contains("24 mm long, 8 mm across"), "{}", all[1]);
    // Nothing is drawn off the page.
    for (i, p) in m.pages.iter().enumerate() {
        for o in p {
            use anymanual::draw::Op::*;
            let v: Vec<[f32; 2]> = match o { Fill(_, l) => l.concat(), Line(_, _, _, l) => l.clone(), Text(a, ..) => vec![*a] };
            assert!(v.iter().all(|v| v[0] >= 20.0 && v[0] <= 575.0 && v[1] >= 20.0 && v[1] <= 830.0), "page {} {o:?}", i + 1);
        }
    }
    let pdf = page::pdf(&m.pages, "x");
    // Every object is where the table says.
    let tail = String::from_utf8_lossy(&pdf[pdf.len() - 60..]).to_string();
    let at: usize = tail.split("startxref\n").nth(1).unwrap().lines().next().unwrap().parse().unwrap();
    let table = String::from_utf8_lossy(&pdf[at..]).to_string();
    for (i, l) in table.lines().skip(3).take_while(|l| l.ends_with("n ")).enumerate() {
        let o: usize = l[..10].parse().unwrap();
        assert!(pdf[o..].starts_with(format!("{} 0 obj", i + 1).as_bytes()));
    }
    let html = page::html(&m, "a<b");
    assert_eq!(html.matches("<svg").count(), m.pages.len());
    assert!(!html.contains("odd <name>") && html.contains("<title>a&lt;b"));
    assert!(page::csv(&p).starts_with("part,pieces") && page::csv(&p).lines().count() == 4);
    anymanual::json::Json::parse(&page::json(&p)).expect("the plan is JSON");
}

#[test]
fn packing_comes_back() {
    let mut r = 7u32;
    let mut next = || { r ^= r << 13; r ^= r >> 17; r ^= r << 5; r };
    for n in [0usize, 1, 3, 4, 5, 257, 258, 259, 40000, 100_000] {
        for d in [(0..n).map(|i| (i / 300) as u8).collect::<Vec<_>>(), (0..n).map(|_| next() as u8).collect(), (0..n).map(|_| b"ab 1"[next() as usize % 4]).collect()] {
            let z = anymanual::png::zlib(&d);
            assert_eq!(anymanual::zip::inflate(&z[2..z.len() - 4], n).as_deref(), Some(&d[..]), "{n}");
        }
    }
}

/// Damaged files end in an answer or an error, never in a crash. FUZZ=n for a longer run.
#[test]
fn damaged_files() {
    let n: u32 = std::env::var("FUZZ").ok().and_then(|n| n.parse().ok()).unwrap_or(300);
    let t = table();
    let files = [stl_file(&t), stl_text(&t), obj_file(&t), zip_file("3D/3dmodel.model", model_xml(&t).as_bytes(), false), zip_file("a.model", model_xml(&t).as_bytes(), true), glb_file(&t)];
    let ids: Vec<usize> = (0..files.len()).collect();
    anymanual::plan::each(&ids, |&f| {
        let mut r = 0x9E37_79B9u32 ^ f as u32;
        let mut next = move || { r ^= r << 13; r ^= r >> 17; r ^= r << 5; r as usize };
        for _ in 0..n {
            let mut d = files[f].clone();
            for _ in 0..1 + next() % 6 {
                let i = next() % d.len().max(1);
                match next() % 6 {
                    0 => d.truncate(i.max(1)),
                    1 => d[i] = next() as u8,
                    2 => d[i] = [0, 255, b'9', b'-', b'"', b'e'][next() % 6],
                    3 => { let j = next() % d.len(); d.swap(i, j) }
                    4 => { let e = (i + next() % 40).min(d.len()); if d.len() > e - i { d.drain(i..e); } }
                    _ => { let e = (i + 4).min(d.len()); d[i..e].fill([0, 255, 127][next() % 3]) }
                }
            }
            if let Ok((parts, p)) = read(&d, Options::default(), &|_| None) {
                sound(&parts, &p);
                let m = page::manual(&parts, &p, "x");
                page::png(m.steps.last().unwrap(), page::STEP, 0.5);
            }
        }
    });
}

fn program(args: &[&str], input: &[u8]) -> (i32, String, String) {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let mut c = Command::new(env!("CARGO_BIN_EXE_anymanual")).args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let _ = c.stdin.take().unwrap().write_all(input);
    let o = c.wait_with_output().unwrap();
    (o.status.code().unwrap(), String::from_utf8(o.stdout).unwrap(), String::from_utf8(o.stderr).unwrap())
}

#[test]
fn command_line() {
    let dir = format!("{}/cli", env!("CARGO_TARGET_TMPDIR"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let at = |n: &str| format!("{dir}/{n}");
    std::fs::write(at("my_shelf.obj"), obj_file(&shelf())).unwrap();
    let (c, o, e) = program(&[&at("my_shelf.obj")], b"");
    assert!(c == 0 && o.contains("18 parts of 4 kinds, 5 steps"), "{o}{e}");
    let pdf = std::fs::read(at("my_shelf.pdf")).unwrap();
    assert!(pdf.starts_with(b"%PDF") && String::from_utf8_lossy(&pdf).contains("/Title(my shelf)"));
    let args = [&at("my_shelf.obj"), "-o", &at("a.html"), "-o", &at("a.json"), "-o", &at("a.csv"), "-o", &at("a.png"), "--title", "Bookcase", "--most", "3"].map(String::from);
    assert_eq!(program(&args.iter().map(|s| s.as_str()).collect::<Vec<_>>(), b"").0, 0);
    assert!(std::fs::read_to_string(at("a.html")).unwrap().contains(">Bookcase</text>"));
    let j = anymanual::json::Json::parse(&std::fs::read_to_string(at("a.json")).unwrap()).unwrap();
    let steps = j.get("steps").list();
    assert!(steps.len() > 5 && steps.iter().all(|s| s.get("put").list().len() <= 3));
    assert!((1..=steps.len()).all(|i| std::fs::read(at(&format!("a-{i}.png"))).unwrap().starts_with(b"\x89PNG")));
    assert!(std::fs::read_to_string(at("a.csv")).unwrap().contains("18,300,564"));
    let m = at("my_shelf.obj");
    for wrong in [&["--what"][..], &["none.stl"], &[&m, "-o"], &[&m, "-o", "x.docx"], &[&m, "--unit", "-1"], &[&m, "--up", "x"], &[&m, &m], &[&m, "--most", "0"]] {
        let (c, _, e) = program(wrong, b"");
        assert!(c == 2 && !e.is_empty(), "{wrong:?}");
    }
    assert!(program(&["--version"], b"").1.contains(env!("CARGO_PKG_VERSION")));
    assert!(program(&["--help"], b"").1.contains("--title") && program(&["spec"], b"").1.contains(".3mf"));
}

#[test]
fn mcp() {
    let dir = env!("CARGO_TARGET_TMPDIR").replace('\\', "/");
    std::fs::write(format!("{dir}/mcp.obj"), obj_file(&table())).unwrap();
    let call = |id: usize, name: &str, args: String| format!(r#"{{"jsonrpc":"2.0","id":{id},"method":"tools/call","params":{{"name":"{name}","arguments":{args}}}}}"#);
    let input = [
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{}}}"#.to_string(),
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#.into(),
        call(3, "plan", format!(r#"{{"path":"{dir}/mcp.obj","step":1,"most":2}}"#)),
        call(4, "make", format!(r#"{{"path":"{dir}/mcp.obj","out":"{dir}/mcp.pdf","unit":"cm"}}"#)),
        call(5, "plan", format!(r#"{{"path":"{dir}/mcp.obj","step":9}}"#)),
        call(6, "spec", "{}".into()),
    ]
    .join("\n");
    let (_, o, _) = program(&["mcp"], input.as_bytes());
    let a: Vec<_> = o.lines().map(|l| anymanual::json::Json::parse(l).unwrap()).collect();
    assert_eq!(a.len(), 6);
    assert_eq!(a[1].get("result").get("tools").list().len(), 3);
    let r = a[2].get("result").get("content").list();
    assert_eq!(anymanual::json::Json::parse(r[0].get("text").str().unwrap()).unwrap().get("steps").list().len(), 2);
    assert!(r[1].get("data").str().unwrap().starts_with("iVBORw0KGgo"));
    assert!(a[3].get("result").get("content").list()[1].get("text").str().unwrap().contains("4000.0"));
    assert!(std::fs::read(format!("{dir}/mcp.pdf")).unwrap().starts_with(b"%PDF"));
    assert_eq!(*a[4].get("result").get("isError"), anymanual::json::Json::Bool(true));
    // Kept to its folder.
    let (_, o, _) = program(&["mcp", "--local"], call(1, "plan", r#"{"path":"C:/Windows/x.obj"}"#.into()).as_bytes());
    assert!(o.contains("not in this folder"), "{o}");
}

/// A six-sided prism, or a hole of that shape in a round head, `flat` mm between its sides.
fn six(name: &str, at: V, flat: f32, h: f32, head: Option<f32>) -> Part {
    let ring = |r: f32, n: usize, z: f32| -> Vec<V> {
        (0..24)
            .map(|i| {
                let i = i * n / 24 * 24 / n;
                let t = i as f32 / 24.0 * std::f32::consts::TAU;
                [at[0] + r * t.cos(), at[1] + r * t.sin(), at[2] + z]
            })
            .collect()
    };
    let corner = flat / 3f32.sqrt();
    let mut t: Vec<Tri> = vec![];
    let mut wall = |a: &[V], b: &[V]| {
        (0..24).for_each(|i| {
            let j = (i + 1) % 24;
            t.extend([[a[i], a[j], b[j]], [a[i], b[j], b[i]]])
        })
    };
    let flat_end = |z: f32| vec![[at[0], at[1], at[2] + z]; 24];
    match head {
        None => {
            wall(&flat_end(0.0), &ring(corner, 6, 0.0));
            wall(&ring(corner, 6, 0.0), &ring(corner, 6, h));
            wall(&ring(corner, 6, h), &flat_end(h));
        }
        Some(r) => {
            wall(&flat_end(0.0), &ring(r, 24, 0.0));
            wall(&ring(r, 24, 0.0), &ring(r, 24, h));
            wall(&ring(r, 24, h), &ring(corner, 6, h));
            wall(&ring(corner, 6, h), &ring(corner, 6, h / 2.0));
            wall(&ring(corner, 6, h / 2.0), &flat_end(h / 2.0));
        }
    }
    // Triangles without an area come from the ends, and the walls look outwards.
    t.retain(|t| {
        let (a, b): (V, V) = (
            std::array::from_fn(|k| t[1][k] - t[0][k]),
            std::array::from_fn(|k| t[2][k] - t[0][k]),
        );
        (0..3).any(|k| (a[k] * b[(k + 1) % 3] - a[(k + 1) % 3] * b[k]).abs() > 1e-9)
    });
    t.iter_mut().for_each(|t| t.swap(1, 2));
    if t.iter()
        .map(|t| {
            t[0][0] * (t[1][1] * t[2][2] - t[1][2] * t[2][1])
                - t[0][1] * (t[1][0] * t[2][2] - t[1][2] * t[2][0])
                + t[0][2] * (t[1][0] * t[2][1] - t[1][1] * t[2][0])
        })
        .sum::<f32>()
        < 0.0
    {
        t.iter_mut().for_each(|t| t.swap(1, 2));
    }
    Part {
        name: name.into(),
        tris: t,
    }
}

#[test]
fn tools_are_read_from_the_shape() {
    let base = || block("Base", [-50.0, -50.0, 0.0], [100.0, 100.0, 10.0]);
    let with = |p: Part| {
        let p = made(&[base(), p]);
        (p.kinds[1].tool.clone(), page::json(&p))
    };
    // An M3 screw has a head of 5.5 mm and a hole of 2.5, an M3 nut is 5.5 mm wide.
    let (tool, json) = with(six("Screw", [0.0, 0.0, 10.0], 2.5, 3.0, Some(2.75)));
    assert_eq!(tool.as_deref(), Some("2.5 mm hex key"));
    assert!(
        json.contains(r#""tools":["2.5 mm hex key"]"#)
            && json.contains("You need the 2.5 mm hex key."),
        "{json}"
    );
    assert_eq!(
        with(six("Nut", [0.0, 0.0, 10.0], 5.5, 2.4, None))
            .0
            .as_deref(),
        Some("5.5 mm wrench")
    );
    assert_eq!(with(rod("Pin", [0.0, 0.0, 10.0], 2.75, 9.0, 2)).0, None);
    // A foot with a hole for a nut is no screw.
    assert_eq!(
        with(six("Foot", [0.0, 0.0, 10.0], 8.0, 9.0, Some(20.0))).0,
        None
    );
}

#[test]
fn what_falls_over_is_said_once() {
    let p = [
        block("Beam", [0.0, 0.0, 50.0], [300.0, 40.0, 20.0]),
        block("Left foot", [0.0, 0.0, 0.0], [40.0, 40.0, 50.0]),
        block("Right foot", [262.0, 0.0, 0.0], [38.0, 40.0, 50.0]),
    ];
    let m = made(&p);
    assert_eq!(
        m.steps.iter().map(|s| s.falls).collect::<Vec<_>>(),
        [true, false]
    );
    assert!(page::say(&m.steps[0], &m).starts_with("Hold it"));
    // Without its second foot it never stands, so nobody needs to be told.
    assert!(!made(&p[..2]).steps[0].falls);
}

#[test]
fn what_a_later_step_shuts_off_is_listed() {
    // A box of a tray and a lid around a ball that lies in it.
    let p = [
        block("Floor", [0.0, 0.0, 0.0], [60.0, 60.0, 5.0]),
        block("Wall", [0.0, 0.0, 5.0], [5.0, 60.0, 30.0]),
        block("Wall", [55.0, 0.0, 5.0], [5.0, 60.0, 30.0]),
        block("End", [5.0, 0.0, 5.0], [50.0, 5.0, 30.0]),
        block("End", [5.0, 55.0, 5.0], [50.0, 5.0, 30.0]),
        block("Weight", [20.0, 20.0, 5.0], [20.0, 20.0, 10.0]),
        block("Lid", [0.0, 0.0, 35.0], [60.0, 60.0, 5.0]),
    ];
    let m = made(&p);
    // The planner may close the box with the lid or with the floor; the weight is in before, and that step shuts it in.
    let (weight, last) = (
        step_of(&m, 5),
        (0..7)
            .filter(|&i| i != 5)
            .map(|i| step_of(&m, i))
            .max()
            .unwrap(),
    );
    assert!(weight < last, "{:?}", m.steps);
    assert_eq!(m.steps[weight - 1].shut, [(5, last - 1)]);
}
