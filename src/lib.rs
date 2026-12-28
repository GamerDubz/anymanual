//! Turns a 3D model of something made of parts into a building manual.

pub mod draw;
pub mod fit;
#[cfg(not(target_arch = "wasm32"))]
pub mod http;
pub mod json;
pub mod load;
pub mod mcp;
pub mod page;
pub mod plan;
pub mod png;
pub mod rules;
#[cfg(target_arch = "wasm32")]
mod web;
pub mod zip;

use load::Part;
use plan::Plan;

/// How the manual is made.
#[derive(Clone, Copy)]
pub struct Options {
    pub how: load::How,
    /// Alike parts put on in one step at most.
    pub most: usize,
}
impl Default for Options {
    fn default() -> Self {
        Options { how: Default::default(), most: 8 }
    }
}

/// Reads a model and works out how to build it.
pub fn read(data: &[u8], o: Options, other: &dyn Fn(&str) -> Option<Vec<u8>>) -> Result<(Vec<Part>, Plan), String> {
    read_with(data, o, other, None)
}

/// The same, with a file of rules: see `rules`.
pub fn read_with(data: &[u8], o: Options, other: &dyn Fn(&str) -> Option<Vec<u8>>, said: Option<&str>) -> Result<(Vec<Part>, Plan), String> {
    let (parts, joints) = load::load_all(data, o.how, other)?;
    if parts.len() < 2 {
        return Err("the model is a single piece: there is nothing to put together. Export it with its parts apart".into());
    }
    if parts.len() > 2000 {
        return Err(format!("the model has {} parts; 2000 is the most this handles", parts.len()));
    }
    let mut rules = rules::Rules { joints, ..Default::default() };
    if let Some(t) = said {
        rules.read(t, &parts)?;
    }
    let plan = plan::plan_with(&parts, o.most, &rules);
    Ok((parts, plan))
}

/// Pairs of parts that run into each other, or have a gap of up to `near` mm between them, as JSON.
pub fn check(parts: &[Part], near: f32) -> String {
    use json::quote;
    let b = plan::each(parts, fit::Body::new);
    let (open, n) = (|i: usize| !b[i].closed, parts.len());
    let pairs: Vec<(usize, usize)> = (0..n).flat_map(|i| (i + 1..n).map(move |j| (i, j))).filter(|&(i, j)| (0..3).all(|k| b[i].bounds[0][k] <= b[j].bounds[1][k] + near && b[j].bounds[0][k] <= b[i].bounds[1][k] + near)).collect();
    let found = plan::each(&pairs, |&(i, j)| {
        let deep = fit::overlap(&b[i], &b[j]);
        // Round things made of flat faces run into each other by hairs.
        let (what, mm) = if deep > 0.02 { ("overlap", deep) } else { ("gap", fit::gap(&b[i], &b[j], near)) };
        (what == "overlap" || mm > 0.02 && mm < near).then(|| format!(r#"{{"a":{i},"b":{j},"a_name":{},"b_name":{},"{what}_mm":{mm:.2}}}"#, quote(&parts[i].name), quote(&parts[j].name)))
    });
    let list: Vec<_> = found.into_iter().flatten().collect();
    format!(r#"{{"parts":{n},"close_pairs":{},"not_closed":[{}],"pairs":[{}]}}"#, pairs.len(), (0..n).filter(|&i| open(i)).map(|i| i.to_string()).collect::<Vec<_>>().join(","), list.join(","))
}
