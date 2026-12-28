//! The command line, the MCP server and the web server.

use anymanual::http::Reply;
use anymanual::json::Json;
use anymanual::load::{How, Part};
use anymanual::mcp::Content;
use anymanual::page::{self, Manual, manual};
use anymanual::plan::Plan;
use anymanual::{Options, http, mcp, read};
use std::process::ExitCode;

const HELP: &str = "anymanual: turns a 3D model made of parts into a building manual

  anymanual MODEL -o OUT.pdf     make the manual: .pdf, .html, .json (the plan), .csv (the cut list),
                                 or .png (one picture for each step: OUT-1.png, OUT-2.png...)
                                 -o may be given several times; without it, MODEL.pdf
      --title TEXT               the name on the cover; else the name of the file
      --unit mm|cm|m|in|N        the unit of the model, when the file does not say
      --up y|z                   the axis that points up in the model
      --most N                   put at most N alike parts on in one step (8)
  anymanual mcp [--local]        MCP server for AI agents; --local keeps it to files in this folder
  anymanual serve [HOST:PORT]    the web page on this computer (127.0.0.1:8091)
  anymanual spec                 what it reads and how it decides

Reads .stl, .obj, .3mf, .glb and .gltf. Exit code: 0 done, 2 something was wrong.
";

const SPEC: &str = "Models
  .3mf .glb .gltf .obj   each object or node is a part, with its name
  .stl                   pieces that do not hang together are parts
  A file with a single object is taken apart the same way as an STL. STEP: export it as 3MF, GLB or OBJ first.
  glTF is in metres with y up, 3MF names its unit, the others count as mm with z up; --unit and --up change that.

How the order is found
  Every part is tried along the upright and level axes and up to five more directions that faces of the model look in. A part can
  come off along a direction if nothing is in its way. Small parts come off first, then high ones, and what is left must
  hang together. The manual is this order backwards.
  Parts drawn into each other (a screw in a board without a hole) are taken as sitting in a hole.
  If nothing comes off alone, the smallest group that moves as one is built apart and then added.
  If everything locks, the part held least is marked to be fitted by hand (by_hand in the JSON).
  Only straight moves are tried: nothing is turned, bent or screwed in thought.
  It does not know about glue, screws that are not in the model, or how heavy a thing is to hold.

Parts of the same shape share a letter. Mirror images are different parts.
The cut list holds straight-sided pieces at least 60 mm long and 2 mm thick, by thickness, width and length.
";

const TOOLS: &str = r#"[{"name":"make","description":"Make a building manual (PDF or HTML) from a 3D model made of parts (.stl .obj .3mf .glb .gltf). Works out the building order itself. Returns the plan as JSON: kinds of parts with sizes in mm, and steps.","inputSchema":{"type":"object","properties":{"path":{"type":"string","description":"the model"},"out":{"type":"string","description":"file to write: .pdf, .html, .json, .csv (cut list) or .png (a picture for each step)"},"title":{"type":"string"},"unit":{"type":"string","description":"mm, cm, m, in, or mm in one unit"},"up":{"type":"string","enum":["y","z"]},"most":{"type":"integer","description":"most alike parts in one step"}},"required":["path","out"]}},{"name":"plan","description":"Work out how to build a 3D model without writing a file: kinds of parts with sizes in mm, and steps. With step, also returns a picture of that step; step 0 is the finished thing.","inputSchema":{"type":"object","properties":{"path":{"type":"string"},"step":{"type":"integer"},"unit":{"type":"string"},"up":{"type":"string","enum":["y","z"]},"most":{"type":"integer"}},"required":["path"]},"annotations":{"readOnlyHint":true}},{"name":"spec","description":"What it reads and how it decides","inputSchema":{"type":"object","properties":{}},"annotations":{"readOnlyHint":true}}]"#;

const PAGE: &str = include_str!("../web/index.html");
const WASM: &[u8] = include_bytes!("../web/anymanual.wasm");

/// The choices that the command line and the MCP server share.
fn choose(o: &mut Options, k: &str, v: &str) -> Result<(), String> {
    let bad = || format!("{k} cannot be {v}");
    match k {
        "unit" => {
            let n = match v {
                "mm" => 1.0,
                "cm" => 10.0,
                "m" => 1000.0,
                "in" => 25.4,
                _ => v.parse().ok().filter(|n: &f32| n.is_finite() && *n > 0.0).ok_or_else(bad)?,
            };
            o.how = How { unit: Some(n), ..o.how };
        }
        "up" => o.how = How { up: Some(match v { "y" => 1, "z" => 2, _ => return Err(bad()) }), ..o.how },
        _ => o.most = v.parse().ok().filter(|n| *n > 0).ok_or_else(bad)?,
    }
    Ok(())
}

fn open(path: &str, o: Options) -> Result<(Vec<Part>, Plan), String> {
    let data = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
    let dir = std::path::Path::new(path).parent().map(|p| p.to_path_buf()).unwrap_or_default();
    // A .gltf may name files next to it, and only those.
    let near = |n: &str| (!n.contains(['/', '\\', ':'])).then(|| std::fs::read(dir.join(n.replace("%20", " "))).ok()).flatten();
    read(&data, o, &near).map_err(|e| format!("{path}: {e}"))
}

fn stem(path: &str) -> String {
    std::path::Path::new(path).file_stem().map_or("Manual".into(), |s| s.to_string_lossy().replace('_', " "))
}

/// Writes one file; returns the names written.
fn write(out: &str, m: &Manual, plan: &Plan, title: &str) -> Result<Vec<String>, String> {
    let save = |to: &str, d: &[u8]| std::fs::write(to, d).map_err(|e| format!("{to}: {e}"));
    match out.rsplit('.').next().unwrap_or("").to_ascii_lowercase().as_str() {
        "pdf" => save(out, &page::pdf(&m.pages, title))?,
        "html" | "htm" => save(out, page::html(m, title).as_bytes())?,
        "json" => save(out, page::json(plan).as_bytes())?,
        "csv" => save(out, page::csv(plan).as_bytes())?,
        "png" => {
            let names: Vec<_> = (1..=m.steps.len()).map(|i| format!("{}-{i}.png", &out[..out.len() - 4])).collect();
            for (n, s) in names.iter().zip(&m.steps) {
                save(n, &page::png(s, page::STEP, 2.0))?;
            }
            return Ok(names);
        }
        _ => return Err(format!("{out}: name it .pdf, .html, .json, .csv or .png")),
    }
    Ok(vec![out.into()])
}

/// Is the folder of `path` this one or inside it?
fn local(path: &str) -> bool {
    let p = std::path::Path::new(path);
    let full = |p: &std::path::Path| std::fs::canonicalize(p).ok();
    let place = full(p).or_else(|| full(p.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(".".as_ref())));
    matches!((place, full(".".as_ref())), (Some(p), Some(d)) if p.starts_with(&d))
}

fn agent(only_local: bool) {
    mcp::serve("anymanual", "Makes building manuals from 3D models. Call plan to see the order and pictures of steps, make to write the manual.", TOOLS, |name, a| {
        if name == "spec" {
            return Ok(vec![Content::Text(SPEC.into())]);
        }
        if name != "make" && name != "plan" {
            return Err(format!("no tool {name}"));
        }
        let path = a.get("path").str().ok_or("give the path of a model")?;
        let out = a.get("out").str();
        if let Some(p) = [Some(path), out].into_iter().flatten().find(|p| only_local && !local(p)) {
            return Err(format!("{p} is not in this folder"));
        }
        let mut o = Options::default();
        for k in ["unit", "up", "most"] {
            if *a.get(k) != Json::Null {
                choose(&mut o, k, &a.get(k).str().map_or(a.get(k).to_string(), String::from))?;
            }
        }
        let (parts, plan) = open(path, o)?;
        let title = a.get("title").str().map_or_else(|| stem(path), String::from);
        let mut answer = vec![];
        if name == "make" {
            let names = write(out.ok_or("give out, the file to write")?, &manual(&parts, &plan, &title), &plan, &title)?;
            answer.push(Content::Text(format!("wrote {}", names.join(", "))));
        }
        answer.push(Content::Text(page::json(&plan)));
        if let (Some(n), "plan") = (a.get("step").num(), name) {
            let m = manual(&parts, &plan, &title);
            answer.push(Content::Png(match n as usize {
                0 => page::png(&m.cover, page::COVER, 1.6),
                n => page::png(m.steps.get(n - 1).ok_or(format!("there are {} steps", m.steps.len()))?, page::STEP, 1.8),
            }));
        }
        Ok(answer)
    });
}

fn answer(method: &str, path: &str, _: &[u8]) -> Reply {
    match (method, path) {
        ("GET", "/") => Reply(200, "text/html; charset=utf-8", PAGE.into()),
        ("GET", "/anymanual.wasm") => Reply(200, "application/wasm", WASM.into()),
        ("GET", "/health") => Reply::health(),
        ("GET", "/spec") => Reply(200, "text/plain; charset=utf-8", SPEC.into()),
        _ => Reply(404, "text/plain", b"not here".to_vec()),
    }
}

fn main() -> ExitCode {
    match cli(std::env::args().skip(1).collect()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("anymanual: {e}");
            ExitCode::from(2)
        }
    }
}

fn cli(args: Vec<String>) -> Result<(), String> {
    match args.first().map(|s| s.as_str()) {
        None | Some("help" | "--help" | "-h") => print!("{HELP}"),
        Some("--version" | "-V") => println!("anymanual {}", env!("CARGO_PKG_VERSION")),
        Some("spec") => print!("{SPEC}"),
        Some("mcp") => agent(args.iter().any(|a| a == "--local")),
        Some("serve") => {
            let addr = args.get(1).map_or("127.0.0.1:8091", |s| s);
            http::serve(addr, answer).map_err(|e| format!("{addr}: {e}"))?;
        }
        _ => return make(args),
    }
    Ok(())
}

fn make(args: Vec<String>) -> Result<(), String> {
    let (mut o, mut model, mut outs, mut title) = (Options::default(), None, vec![], None);
    let mut it = args.into_iter();
    while let Some(a) = it.next() {
        let mut next = || it.next().ok_or(format!("{a} needs a value"));
        match a.as_str() {
            "-o" | "--out" => outs.push(next()?),
            "--title" => title = Some(next()?),
            "--unit" | "--up" | "--most" => choose(&mut o, &a[2..], &next()?)?,
            _ if a.starts_with('-') => return Err(format!("no option {a}; see anymanual --help")),
            _ if model.is_some() => return Err("one model at a time".into()),
            _ => model = Some(a),
        }
    }
    let model = model.ok_or("name a model")?;
    if outs.is_empty() {
        outs.push(std::path::Path::new(&model).with_extension("pdf").to_string_lossy().into());
    }
    let (parts, plan) = open(&model, o)?;
    let title = title.unwrap_or_else(|| stem(&model));
    // The plan and the cut list need no drawings.
    let drawn = outs.iter().any(|o| !o.ends_with(".json") && !o.ends_with(".csv"));
    let m = if drawn { manual(&parts, &plan, &title) } else { Manual { pages: vec![], steps: vec![], cover: vec![] } };
    for out in &outs {
        for n in write(out, &m, &plan, &title)? {
            println!("{n}");
        }
    }
    let hand = plan.steps.iter().filter(|s| s.tight).count();
    println!("{} parts of {} kinds, {} steps", parts.len(), plan.kinds.len(), plan.steps.len());
    if hand > 0 {
        println!("{hand} of the steps lock together and are marked to be fitted by hand: check them");
    }
    Ok(())
}
