//! Turns a 3D model of something made of parts into a building manual.

pub mod draw;
#[cfg(not(target_arch = "wasm32"))]
pub mod http;
pub mod json;
pub mod load;
pub mod mcp;
pub mod page;
pub mod plan;
pub mod png;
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
    let parts = load::load(data, o.how, other)?;
    if parts.len() < 2 {
        return Err("the model is a single piece: there is nothing to put together. Export it with its parts apart".into());
    }
    if parts.len() > 2000 {
        return Err(format!("the model has {} parts; 2000 is the most this handles", parts.len()));
    }
    let plan = plan::plan(&parts, o.most);
    Ok((parts, plan))
}
