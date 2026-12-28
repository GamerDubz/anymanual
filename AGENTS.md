# For agents

- `anymanual MODEL -o plan.json` writes the plan: `kinds` (id, name, count, size_mm, cut, parts) and `steps` (onto, put, push, by_hand).
- Exit code 0: done; 2: something was wrong, said on stderr.
- `by_hand` steps had no straight way in. Look at the picture (`-o x.png`, or the MCP tool `plan` with `step`) before trusting them.
- `src/load.rs` reads models, `src/plan.rs` finds the order, `src/draw.rs` draws one picture, `src/page.rs` lays out pages and writes PDF, SVG
  and PNG, `src/main.rs` is the command line and MCP server, `web/index.html` the page.
- After a change: `bash build.sh`, `cargo test`, `cargo clippy --all-targets`, `node tests/web.mjs`, and look at a PDF.
