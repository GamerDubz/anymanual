//! What the web page calls. It writes a file to `room(len)`, calls `make`, and reads `out(0..4)`: the plan as JSON, the
//! triangles and the edges of every part, the PDF and the pages.

use crate::{Options, draw::Solid, json::quote, load::How, page, read};
use std::cell::RefCell;

thread_local! {
    static IN: RefCell<Vec<u8>> = const { RefCell::new(vec![]) };
    static OUT: RefCell<[Vec<u8>; 5]> = const { RefCell::new([vec![], vec![], vec![], vec![], vec![]]) };
}

#[unsafe(no_mangle)]
pub extern "C" fn room(len: usize) -> *mut u8 {
    IN.with_borrow_mut(|v| {
        *v = vec![0; len];
        v.as_mut_ptr()
    })
}

/// The first `name` bytes are the title. `unit` is mm in a unit, `up` the upright axis; 0 leaves it to the file.
#[unsafe(no_mangle)]
pub extern "C" fn make(name: usize, unit: f32, up: usize) {
    let data = IN.take();
    let (name, data) = data.split_at(name.min(data.len()));
    let name = String::from_utf8_lossy(name);
    let how = How { unit: (unit > 0.0).then_some(unit), up: (up > 0).then_some(up) };
    OUT.set(match read(data, Options { how, ..Default::default() }, &|_| None) {
        Ok((parts, plan)) => {
            // For each part a count, then its numbers.
            let pack = |l: Vec<Vec<f32>>| l.iter().flat_map(|v| (v.len() as u32).to_le_bytes().into_iter().chain(v.iter().flat_map(|f| f.to_le_bytes()))).collect::<Vec<u8>>();
            let tris = pack(parts.iter().map(|p| p.tris.iter().flatten().flatten().copied().collect()).collect());
            let edges = pack(parts.iter().map(|p| Solid::new(p).sharp().flatten().collect()).collect());
            let m = page::manual(&parts, &plan, &name);
            [page::json(&plan).into(), tris, edges, page::pdf(&m.pages, &name), page::html(&m, &name).into()]
        }
        Err(e) => [format!("{{\"error\":{}}}", quote(&e)).into(), vec![], vec![], vec![], vec![]],
    });
}

#[unsafe(no_mangle)]
pub extern "C" fn out(i: usize) -> *const u8 {
    OUT.with_borrow(|o| o[i % 5].as_ptr())
}

#[unsafe(no_mangle)]
pub extern "C" fn len(i: usize) -> usize {
    OUT.with_borrow(|o| o[i % 5].len())
}
