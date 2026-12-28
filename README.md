# anymanual

Turns a 3D model of something made of parts into a building manual, like the one that comes with flat-pack furniture.

```
$ anymanual shelf.3mf
shelf.pdf
18 parts of 4 kinds, 5 steps
```

It works out the order itself: which part comes first, from which side it goes on, and which small parts must be in before a big one
closes them off. You get a PDF with a cover, a parts list, a cut list for wood, and a drawing with arrows for every step.
One small program, no dependencies, nothing leaves your computer.

## Install

Download the program for Windows, Linux or macOS from the [releases](https://github.com/GamerDubz/anymanual/releases), unpack it and run it.
Or install it from [crates.io](https://crates.io/crates/anymanual) with Rust 1.99 or newer:

```
cargo install anymanual
```

## Use

```
anymanual chair.glb -o manual.pdf           or .html, .json (the plan), .csv (the cut list), .png (a picture for each step)
anymanual chair.obj --unit in --up y        when the file does not say its unit or which way is up
anymanual chair.3mf --title "Oak chair" --most 4
anymanual serve                             the web page, on this computer: the model builds itself step by step in 3D
anymanual spec                              what it reads and how it decides
```

It reads `.3mf`, `.glb`, `.gltf`, `.obj` and `.stl`. The parts must be separate objects, or at least separate pieces. From a CAD program,
export the assembly as 3MF, GLB or OBJ; STEP files are not read.

**For AI agents:** `claude mcp add anymanual -- /path/to/anymanual mcp`. Tools: `make`, `plan` (with pictures of steps) and `spec`.
Add `--local` to keep it to files in the current folder.

**On a website:** put `web/index.html` and `web/anymanual.wasm` on any static host. Models are read in the browser.
The local server reports its app name, version, and readiness at `GET /health`.

## What it does not do

- It moves parts in straight lines only. Things that turn, bend or snap are marked "fit together by hand".
- It does not know about glue, about screws that are not in the model, or that a thing may be too heavy to hold while you build.
- Models drawn for looks, with parts sunk into each other, give more "by hand" steps than real CAD.

Read the manual once before you give it to someone.

## How well it works

Its order is right for every test model whose right order is known (a table, a shelf with dowels, a closed box with something inside,
bolted plates and others: see `tests/all.rs`). It also ran on all 221 printer models that come with Cura 5.4: 65 are a single piece and
are refused, and for the other 156 it made 1,678 steps, of which 270 (16%) are marked "by hand". Nobody has checked those 156 orders one by one.

## Build

`bash build.sh` with Rust (made with 1.99) and the `wasm32-unknown-unknown` target. `cargo test` runs the tests; `FUZZ=20000 cargo test
damaged` damages files for longer. `python tools/run_folder.py FOLDER OUT` plans every model in a folder.
Run `node tests/web.mjs` after building to compare native and WASM plans, PDFs,
and HTML manuals on the same model inputs.

## Benchmarks

Medians on Windows 11 with a Ryzen 5 2600. "Program" is a whole run of the command line, with starting up and reading the file. "WASM" is
the browser version, already loaded, in Node 24.

| | Program | WASM |
|---|---:|---:|
| Voron 2 350, whole manual | 723.3 ms | 2,722.3 ms |
| Voron 2 350, plan only | 181.3 ms |  |
| Weedo X40, plan only | 638.6 ms |  |
| Atom 3 Lite, plan only | 483.0 ms |  |
| Size on disk (Windows) | 962 KiB | 283 KiB |

Run `node bench/bench.mjs` after building. It fetches the three printer models from Cura 5.4.0, checks that no result has changed, and
compares with `bench/results.json`, which has every sample. The whole manual is JSON, PDF and HTML; the page makes all of it at once.

## License

MIT. To help, see [CONTRIBUTING.md](CONTRIBUTING.md).
