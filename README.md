# anymanual

Turns a 3D model of something made of parts into a building manual, like the one that comes with flat-pack furniture.

```
$ anymanual shelf.3mf
shelf.pdf
18 parts of 4 kinds, 5 steps
```

It works out the order itself: which part comes first, from which side it goes on, and which small parts must be in before a big one
closes them off. Of the orders that work it takes one that stands by itself where it can, with few changes of direction. Twist locks, threads and tight fits are found by moving the real surfaces past each other. For screws and nuts with six sides it names the hex key or wrench. You get a PDF with a cover, a parts list, a cut list for wood, and a drawing with arrows for every step.
One small program, no dependencies, nothing leaves your computer.

## Install

Download the program for Windows or Linux from the [releases](https://github.com/GamerDubz/anymanual/releases), unpack it and run it.
Or install it, also on a Mac, from [crates.io](https://crates.io/crates/anymanual) with Rust 1.99 or newer:

```
cargo install anymanual
```

### As a plugin for Claude Code or Codex

The plugin has the MCP server and a small skill that tells an agent how to work with it. The plugin needs the program: `anymanual` must be on the PATH, as `cargo install anymanual` puts it.

```
claude plugin marketplace add GamerDubz/anymanual
claude plugin install anymanual@anymanual
```

```
codex plugin marketplace add GamerDubz/anymanual
codex plugin add anymanual@anymanual
```

## Use

```
anymanual chair.glb -o manual.pdf           or .html, .json (the plan), .csv (the cut list), .png (a picture for each step)
anymanual chair.obj --unit in --up y        when the file does not say its unit or which way is up
anymanual chair.3mf --title "Oak chair" --most 4
anymanual door.glb --rules rules.json       hinges and other joints, and what goes on before what
anymanual check chair.glb                   parts that run into each other or nearly touch, with the gap in mm
anymanual serve                             the web page, on this computer: the model builds itself step by step in 3D
anymanual spec                              what it reads and how it decides
```

It reads `.3mf`, `.glb`, `.gltf`, `.obj` and `.stl`. The parts must be separate objects, or at least separate pieces. From a CAD program,
export the assembly as 3MF, GLB or OBJ; STEP files are not read.

To print the parts first, see [the whole way from a model to a manual](https://github.com/GamerDubz/willitprint/blob/master/docs/pipeline.md).

In the web page, **Cut open** cuts through a step at any depth from six sides, and **Measure** gives the distance between two points, on
corners if you click near one. Steps with a close fit also get a cut with its sizes in the PDF.

### Joints and rules

Named joints in a GLB or glTF file are read as [sand3d](https://github.com/Sandflow-ai/sand3d) writes them. For other files, or to say more, write a small file:

```json
{"joints": [{"name": "hinge", "child": "Door", "on": "Frame", "kind": "revolute", "at": [5, 5, 10], "axis": [0, 0, 1], "range": [0, 110]}],
 "before": [["Dowel", "Side"]],
 "together": [["Drawer", "Handle"]]}
```

`before` puts the first on before the second, `together` builds parts apart and puts them on as one. What no order can keep is listed in
the plan as `rules_not_kept`.

**For AI agents:** `claude mcp add anymanual -- /path/to/anymanual mcp`. Tools: `make`, `plan` (with pictures of steps) and `spec`.
Add `--local` to keep it to files in the current folder.

**On a website:** put `web/index.html` and `web/anymanual.wasm` on any static host. Models are read in the browser.
The local server reports its app name, version, and readiness at `GET /health`.

## What it does not do

- Tools are named only for six sides: hex keys from 1.5 to 14 mm and wrenches from 4 to 30 mm. Screws with a cross or a star are not recognised.
- Whether a thing stands is worked out from its shape as if everything had the same weight. It says "hold it" for the main build only.
- It finds straight moves, a turn followed by a straight move, and threads of common pitch. Things that bend or snap, or need a longer
  way round, are marked "fit together by hand".
- A close fit is tested at points and edges of the surfaces, not everywhere. Look at the cut in the manual before you rely on it.
- Hinges and other joints are used when the file or the rules name them; they are not guessed.
- It does not know about glue, about screws that are not in the model, or that a thing may be too heavy to hold while you build.
- Models drawn for looks, with parts sunk into each other, give more "by hand" steps than real CAD.

Read the manual once before you give it to someone.

## How well it works

Its order is right for every test model whose right order is known (a table, a shelf with dowels, a closed box with something inside,
bolted plates and others: see `tests/all.rs`; a twist lock, a
thread, a hinge and others: `tests/close.rs`). It also ran on all 221 printer models that come with Cura 5.4: 65 are a single piece and
are refused, and for the other 156 it made 1,681 steps, of which 265 (16%) are marked "by hand".
205 of those are parts drawn into each other, or with holes in their skin, so no way in can be found. Nobody has checked those 156 orders one by one.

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
| Voron 2 350, whole manual | 1,005.9 ms | 3,379.9 ms |
| Voron 2 350, plan only | 632.7 ms |  |
| Weedo X40, plan only | 815.6 ms |  |
| Atom 3 Lite, plan only | 784.8 ms |  |
| Size on disk (Windows) | 1,369 KiB | 423 KiB |

Planning takes 1.3 to 3.6 times as long as in 1.0.0 on these printers: parts that do not go in straight are now tried again with exact
fits and turns. That search is limited, and models without such parts skip it.

Run `node bench/bench.mjs` after building. It fetches the three printer models from Cura 5.4.0, checks that no result has changed, and
compares with `bench/results.json`, which has every sample. The whole manual is JSON, PDF and HTML; the page makes all of it at once.

## License

MIT. To help, see [CONTRIBUTING.md](CONTRIBUTING.md).
