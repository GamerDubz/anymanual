//! Things that no straight look along a grid takes apart: tight fits, slots, twist locks, threads, hinges and rules.

use anymanual::load::{Part, Tri, V, load_all};
use anymanual::plan::{Plan, plan, plan_with};
use anymanual::rules::Rules;
use std::f32::consts::TAU;

/// A solid from rings of points, each ring above the one before, closed at both ends.
fn stack(name: &str, rings: &[Vec<V>]) -> Part {
    let mut t: Vec<Tri> = vec![];
    let n = rings[0].len();
    for w in rings.windows(2) {
        for i in 0..n {
            let j = (i + 1) % n;
            t.extend([[w[0][i], w[0][j], w[1][j]], [w[0][i], w[1][j], w[1][i]]]);
        }
    }
    let mid = |r: &[V]| -> V { std::array::from_fn(|k| r.iter().map(|v| v[k]).sum::<f32>() / n as f32) };
    let (lo, hi) = (&rings[0], &rings[rings.len() - 1]);
    for i in 0..n {
        let j = (i + 1) % n;
        t.extend([[mid(lo), lo[j], lo[i]], [mid(hi), hi[i], hi[j]]]);
    }
    Part { name: name.into(), tris: t }
}
/// Walls between an outer and an inner outline of as many points, from one height to another.
fn tube(name: &str, outer: &[Vec<V>], inner: &[Vec<V>]) -> Part {
    let n = outer[0].len();
    let mut t: Vec<Tri> = vec![];
    let mut wall = |a: &[V], b: &[V]| (0..n).for_each(|i| { let j = (i + 1) % n; t.extend([[a[i], a[j], b[j]], [a[i], b[j], b[i]]]) });
    outer.windows(2).for_each(|w| wall(&w[0], &w[1]));
    inner.windows(2).for_each(|w| wall(&w[1], &w[0]));
    wall(&inner[0], &outer[0]);
    wall(&outer[outer.len() - 1], &inner[inner.len() - 1]);
    Part { name: name.into(), tris: t }
}
fn ring(r: impl Fn(f32) -> f32, z: f32, n: usize) -> Vec<V> {
    (0..n).map(|i| { let a = i as f32 / n as f32 * TAU; [r(a) * a.cos(), r(a) * a.sin(), z] }).collect()
}
fn square(half: f32, z: f32, n: usize) -> Vec<V> {
    ring(|a| half / a.cos().abs().max(a.sin().abs()), z, n)
}
fn shift(mut p: Part, by: V) -> Part {
    p.tris.iter_mut().flatten().for_each(|v| *v = [v[0] + by[0], v[1] + by[1], v[2] + by[2]]);
    p
}
fn hands(p: &Plan) -> usize {
    p.steps.iter().filter(|s| s.tight).count()
}

/// A cap whose two lugs sit under the rim of a neck with two gaps in it.
fn bayonet() -> Vec<Part> {
    let n = 96;
    // The gaps are a quarter turn away from the lugs.
    let near = |a: f32, at: f32, wide: f32| { let d = (a - at).rem_euclid(TAU / 2.0); d.min(TAU / 2.0 - d) < wide };
    let key = |a: f32| if near(a, 0.0, 0.25) { 14.0 } else { 10.0 };
    let gap = |a: f32| if near(a, TAU / 4.0, 0.35) { 14.5 } else { 10.5 };
    let wide = |_: f32| 14.5;
    let neck = tube("Neck", &[square(20.0, 0.0, n), square(20.0, 30.0, n)], &[ring(wide, 0.0, n), ring(wide, 20.0, n), ring(gap, 20.0, n), ring(gap, 30.0, n)]);
    let plug = stack("Plug", &[ring(key, 12.0, n), ring(key, 19.5, n), ring(|_| 10.0, 19.5, n), ring(|_| 10.0, 30.5, n), ring(|_| 24.0, 30.5, n), ring(|_| 24.0, 36.0, n)]);
    // The floor keeps it from falling through.
    vec![neck, plug, shift(stack("Floor", &[square(20.0, -4.0, n), square(20.0, 0.0, n)]), [0.0; 3])]
}

/// A thread of pitch 2 in a plate, drawn with `room` mm around it.
fn thread(room: f32) -> Vec<Part> {
    let (n, per) = (48, 16);
    let r = move |z: f32, add: f32| move |a: f32| { let p = (z / 2.0 - a / TAU).rem_euclid(1.0); 5.0 + add + (0.5 - (p - 0.5).abs()) * 2.4 };
    let rings = |from: i32, to: i32, add: f32| (from..=to).map(|i| { let z = i as f32 * 2.0 / per as f32; ring(r(z, add), z, n) }).collect::<Vec<_>>();
    let mut bolt = rings(-24, 128, 0.0);
    bolt.push(ring(|_| 11.0, 16.05, n));
    bolt.push(ring(|_| 11.0, 20.0, n));
    vec![tube("Plate", &[square(20.0, 0.0, n), square(20.0, 16.0, n)], &rings(0, 128, room)), stack("Bolt", &bolt)]
}

#[test]
fn a_twist_lock_turns_and_lifts() {
    let p = bayonet();
    let q = plan(&p[..2], 8);
    assert_eq!(hands(&q), 0, "{:?}", q.steps);
    let s = q.steps.last().unwrap();
    let t = s.close.as_ref().unwrap()[0].expect("it turns");
    assert!(t.pitch == 0.0 && (t.degrees.abs() - 90.0).abs() < 31.0 && t.axis[2].abs() > 0.99, "{t:?}");
    assert!(t.at[0].hypot(t.at[1]) < 0.1, "about its middle: {t:?}");
    assert!(s.play.is_some_and(|p| (0.2..0.6).contains(&p)), "{:?}", s.play);
}

#[test]
fn a_thread_is_screwed() {
    let p = thread(0.25);
    let b: Vec<_> = p.iter().map(anymanual::fit::Body::new).collect();
    assert!(b.iter().all(|b| b.closed));
    let out = anymanual::fit::Turn { at: [0.0; 3], axis: [0.0, 0.0, 1.0], degrees: 360.0, pitch: 2.0 };
    assert_eq!(anymanual::fit::turns(&b[1], &b[0], &anymanual::fit::Turn { pitch: 1.0, ..out }, 0.1), 0.0, "another pitch jams");
    assert_eq!(anymanual::fit::turns(&b[1], &b[0], &out, 0.1), 360.0);
    let q = plan(&p, 8);
    assert_eq!(hands(&q), 0, "{:?}", q.steps);
    let t = q.steps[0].close.as_ref().unwrap()[0].expect("it turns");
    assert_eq!(t.pitch.abs(), 2.0, "{t:?}");
    assert!(t.degrees.abs() > 8.0 * 360.0, "all the way out: {t:?}");
    // Drawn into the plate by half a millimetre it is no fit, and must not be called one.
    assert_eq!(hands(&plan(&thread(-0.5), 8)), 1);
}

#[test]
fn a_tight_slide_at_an_odd_angle() {
    // A square peg, coarse and exactly as wide as its hole, leaning along a way no large face looks in.
    let n = 40;
    let lean = |p: Part| { let (s, c) = 0.45f32.sin_cos(); let (u, w) = 0.3f32.sin_cos(); Part { tris: p.tris.iter().map(|t| t.map(|v| { let q = [v[0] * c + v[2] * s, v[1], v[2] * c - v[0] * s]; [q[0] * w - q[1] * u, q[0] * u + q[1] * w, q[2]] })).collect(), ..p } };
    let hole = tube("Block", &[square(30.0, 0.0, n), square(30.0, 40.0, n)], &[ring(|_| 6.0, 0.0, n), ring(|_| 6.0, 40.0, n)]);
    let mut pin = vec![ring(|_| 6.0, 5.0, n), ring(|_| 6.0, 45.0, n)];
    pin.extend([ring(|_| 8.0, 45.0, n), ring(|_| 8.0, 48.0, n)]);
    let q = plan(&[lean(hole), lean(stack("Pin", &pin))], 8);
    assert_eq!(hands(&q), 0, "{:?}", q.steps);
}

#[test]
fn what_is_shut_in_stays_by_hand() {
    // A ball in a closed shell: no motion frees it, and none may be claimed.
    let n = 32;
    let cube = |h: f32| [square(h, 20.0 - h, n), square(h, 20.0 + h, n)];
    let mut shell = stack("Shell", &cube(20.0));
    shell.tris.extend(stack("", &cube(15.0)).tris.iter().map(|t| [t[0], t[2], t[1]]));
    let q = plan(&[shell, stack("Core", &[square(8.0, 12.0, n), square(8.0, 28.0, n)])], 8);
    assert_eq!(hands(&q), 1, "{:?}", q.steps);
}

fn block(name: &str, at: V, size: V) -> Part {
    let (x, y) = (size[0] / 2.0, size[1] / 2.0);
    let r = |z: f32| vec![[at[0], at[1], z], [at[0] + 2.0 * x, at[1], z], [at[0] + 2.0 * x, at[1] + 2.0 * y, z], [at[0], at[1] + 2.0 * y, z]];
    stack(name, &[r(at[2]), r(at[2] + size[2])])
}

#[test]
fn rules_change_the_order() {
    let p = vec![block("Base", [0.0; 3], [100.0, 100.0, 10.0]), block("Post.001", [10.0, 10.0, 10.0], [10.0, 10.0, 50.0]), block("Post.002", [80.0, 80.0, 10.0], [10.0, 10.0, 50.0]), block("Sign", [40.0, 40.0, 10.0], [20.0, 20.0, 5.0])];
    let at = |q: &Plan, i: usize| q.steps.iter().position(|s| s.put.iter().any(|g| g.0.contains(&i))).map_or(0, |s| s + 1);
    for (rule, first, then) in [(r#"{"before":[["Sign","Post"]]}"#, 3, 1), (r#"{"before":[["Post","Sign"]]}"#, 1, 3)] {
        let mut r = Rules::default();
        r.read(rule, &p).unwrap();
        let q = plan_with(&p, 8, &r);
        assert!(at(&q, first) < at(&q, then) && q.broken.is_empty(), "{rule}: {:?}", q.steps);
    }
    let mut r = Rules::default();
    r.read(r#"{"together":[["Base","Sign"]]}"#, &p).unwrap();
    let q = plan_with(&p, 8, &r);
    assert!(q.steps.iter().any(|s| s.on.len() == 1 && s.put[0].0.len() == 1 && (s.on[0], s.put[0].0[0]) == (0, 3) || (s.on[0], s.put[0].0[0]) == (3, 0)), "{:?}", q.steps);
    for (bad, says) in [("[]", "object"), (r#"{"before":[["Sign","Leg"]]}"#, "Leg"), (r#"{"before":[["Sign"]]}"#, "pair"), (r#"{"joints":[{"name":"h","child":"Sign","on":"Base"}]}"#, "axis"), (r#"{"slack_mm":99}"#, "slack")] {
        assert!(Rules::default().read(bad, &p).unwrap_err().contains(says), "{bad}");
    }
}

/// A door between two knuckles on a pin that is part of the frame: it only leaves because the joint says so.
fn door() -> Vec<Part> {
    vec![block("Frame", [0.0; 3], [10.0, 10.0, 100.0]), block("Door", [4.0, 4.0, 10.0], [80.0, 2.0, 80.0]), block("Lintel", [0.0, 0.0, 100.0], [100.0, 10.0, 10.0]), block("Sill", [0.0, 0.0, -10.0], [100.0, 10.0, 10.0])]
}

#[test]
fn a_joint_frees_what_the_drawing_locks() {
    let p = door();
    let mut r = Rules::default();
    r.read(r#"{"joints":[{"name":"door_hinge","child":"Door","on":"Frame","kind":"revolute","at":[5,5,10],"axis":[0,0,1],"range":[-90,90]}]}"#, &p).unwrap();
    let q = plan_with(&p, 8, &r);
    assert_eq!(hands(&q), 0, "{:?}", q.steps);
    assert!(q.steps.iter().any(|s| s.joint == Some(0)));
}

#[test]
fn joints_come_with_the_file() {
    // As sand3d writes them: a node for the joint, hung on the parent, with the child under it. Metres, y up.
    let mut bin = vec![];
    let one = [[0f32, 0.0, 0.0], [0.1, 0.0, 0.0], [0.0, 0.1, 0.0], [0.0, 0.0, 0.1]];
    [[0, 2, 1], [0, 1, 3], [1, 2, 3], [0, 3, 2]].iter().flatten().for_each(|&i: &usize| one[i].iter().for_each(|c| bin.extend(c.to_le_bytes())));
    let mut j = format!(r#"{{"asset":{{"version":"2.0"}},"scene":0,"scenes":[{{"nodes":[0]}}],"nodes":[{{"name":"Cab","mesh":0,"children":[1]}},{{"name":"hinge","translation":[0.2,0.3,0],"extras":{{"s3d_joint":{{"name":"door_hinge","type":"revolute","axis":[0,1,0],"lower":0,"upper":1.5707964,"value":0}}}},"children":[2]}},{{"name":"Door","mesh":0,"children":[3]}},{{"name":"Knob","mesh":0,"translation":[0.1,0,0]}}],"meshes":[{{"primitives":[{{"attributes":{{"POSITION":0}}}}]}}],"bufferViews":[{{"buffer":0,"byteLength":{0}}}],"accessors":[{{"bufferView":0,"componentType":5126,"count":12,"type":"VEC3"}}],"buffers":[{{"byteLength":{0}}}]}}"#, bin.len());
    while j.len() % 4 > 0 {
        j.push(' ');
    }
    let mut d = b"glTF\x02\0\0\0".to_vec();
    d.extend(((28 + j.len() + bin.len()) as u32).to_le_bytes());
    d.extend((j.len() as u32).to_le_bytes());
    d.extend(b"JSON");
    d.extend(j.bytes());
    d.extend((bin.len() as u32).to_le_bytes());
    d.extend(b"BIN\0");
    d.extend(bin);
    let (parts, joints) = load_all(&d, Default::default(), &|_| None).unwrap();
    let id = |n: &str| parts.iter().position(|p| p.name == n).unwrap();
    assert_eq!(joints.len(), 1);
    let h = &joints[0];
    let mut child = h.child.clone();
    child.sort();
    let mut want = vec![id("Door"), id("Knob")];
    want.sort();
    assert!(h.name == "door_hinge" && h.kind == "revolute" && child == want && h.on == [id("Cab")], "{h:?}");
    let near = |a: V, b: V| (0..3).all(|k| (a[k] - b[k]).abs() < 0.01);
    assert!(near(h.axis.unwrap(), [0.0, 0.0, 1.0]) && near(h.at, [200.0, 0.0, 300.0]), "{h:?}");
    assert!((h.range.unwrap()[1] - 90.0).abs() < 0.01);
}

/// The rules, the clearances and the way it is said, as people and agents ask for them.
#[test]
fn the_program_takes_rules_and_lists_clearances() {
    use std::process::Command;
    let dir = std::env::temp_dir().join(format!("anymanual-close-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let save = |name: &str, parts: &[Part]| {
        let (mut s, mut n) = (String::new(), 0);
        for p in parts {
            s += &format!("o {}\n", p.name);
            for t in &p.tris {
                t.iter().for_each(|v| s += &format!("v {} {} {}\n", v[0], v[1], v[2]));
                s += &format!("f {} {} {}\n", n + 1, n + 2, n + 3);
                n += 3;
            }
        }
        let f = dir.join(name);
        std::fs::write(&f, s).unwrap();
        f
    };
    let run = |args: &[&std::ffi::OsStr]| {
        let o = Command::new(env!("CARGO_BIN_EXE_anymanual")).args(args).output().unwrap();
        (o.status.code(), String::from_utf8(o.stdout).unwrap() + &String::from_utf8(o.stderr).unwrap())
    };
    let (door, twist, rules, out) = (save("door.obj", &door()), save("twist.obj", &bayonet()[..2]), dir.join("rules.json"), dir.join("plan.json"));
    let deep = save("deep.obj", &[block("Post", [0.0; 3], [10.0; 3]), block("Cap", [0.0, 0.0, 8.0], [10.0; 3])]);
    let (code, said) = run(&["check".as_ref(), twist.as_ref()]);
    assert!(code == Some(0) && said.contains(r#""a_name":"Neck","b_name":"Plug","gap_mm":0.50"#), "{said}");
    let (_, said) = run(&["check".as_ref(), twist.as_ref(), "--near".as_ref(), "0.3".as_ref()]);
    assert!(said.contains(r#""pairs":[]"#), "{said}");
    let (_, said) = run(&["check".as_ref(), deep.as_ref()]);
    assert!(said.contains(r#""overlap_mm":"#), "{said}");
    std::fs::write(&rules, r#"{"joints":[{"name":"door_hinge","child":"Door","on":"Frame","kind":"revolute","at":[5,5,10],"axis":[0,0,1],"range":[-90,90]}]}"#).unwrap();
    let (code, said) = run(&[door.as_ref(), "--rules".as_ref(), rules.as_ref(), "-o".as_ref(), out.as_ref()]);
    assert_eq!(code, Some(0), "{said}");
    let plan = std::fs::read_to_string(&out).unwrap();
    assert!(plan.contains("door_hinge") && !plan.contains(r#""by_hand":true"#), "{plan}");
    std::fs::write(&rules, r#"{"before":[["Nothing","Door"]]}"#).unwrap();
    let (code, said) = run(&[door.as_ref(), "--rules".as_ref(), rules.as_ref(), "-o".as_ref(), out.as_ref()]);
    assert!(code == Some(2) && said.contains("Nothing"), "{said}");
    // And the same as an agent asks.
    use std::io::Write;
    let mut c = Command::new(env!("CARGO_BIN_EXE_anymanual")).arg("mcp").stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).spawn().unwrap();
    let path = |p: &std::path::Path| p.to_str().unwrap().replace('\\', "/");
    let ask = format!(r#"{{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{{"name":"plan","arguments":{{"path":"{}","clearance":true,"rules":{{"before":[["Plug","Neck"]]}}}}}}}}"#, path(&twist));
    writeln!(c.stdin.take().unwrap(), "{ask}").unwrap();
    let said = String::from_utf8(c.wait_with_output().unwrap().stdout).unwrap();
    assert!(said.contains("clockwise") && said.contains("gap_mm") && said.contains("Plug goes on after Neck") && !said.contains("isError\":true"), "{said}");
    std::fs::remove_dir_all(&dir).unwrap();
}
