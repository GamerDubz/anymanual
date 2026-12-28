# For agents

- `anymanual MODEL -o plan.json` writes the plan: `kinds` (id, name, count, size_mm, cut, parts) and `steps` (onto, put, push, by_hand).
  A step found by the close look has `close_fit`, `play_mm`, `say` and, where a part turns, `put[].turn` (at, axis, degrees, pitch_mm).
- `anymanual check MODEL` lists parts that overlap or nearly touch. `--rules FILE.json` takes joints and an order: see `anymanual spec`.
- Exit code 0: done; 2: something was wrong, said on stderr.
- `by_hand` steps had no way in that was found. Look at the picture (`-o x.png`, or the MCP tool `plan` with `step`) before trusting them.
- `src/load.rs` reads models, `src/plan.rs` finds the order, `src/fit.rs` moves the real surfaces
  where the grid of `plan.rs` sees no way, `src/rules.rs` reads joints and rules, `src/draw.rs` draws one picture, `src/page.rs` lays out pages and writes PDF, SVG
  and PNG, `src/main.rs` is the command line and MCP server, `web/index.html` the page.
- Work limits are counts, never time, and sines are summed in `fit.rs`: every computer must give the same plan.
- After a change: `bash build.sh`, `cargo test`, `cargo clippy --all-targets`, `node tests/web.mjs`, and look at a PDF.
