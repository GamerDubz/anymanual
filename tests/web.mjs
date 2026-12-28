// Compare the JSON plan, PDF and HTML from both builds on the same models.
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { existsSync, mkdtempSync, readFileSync, rmdirSync, unlinkSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

const name = process.platform === "win32" ? "anymanual.exe" : "anymanual";
const binary = process.argv[2] ?? fileURLToPath(new URL(`../target/release/${name}`, import.meta.url));
const wasm = readFileSync(new URL("../web/anymanual.wasm", import.meta.url));
const { instance: { exports: runtime } } = await WebAssembly.instantiate(wasm);
const faces = [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]];

function model(boxes) {
  return Buffer.from(boxes.flatMap(([name, x, y, z, w, d, h], part) => [
    `o ${name}`,
    ...Array.from({ length: 8 }, (_, corner) => `v ${x + (corner & 1) * w} ${y + (corner >> 1 & 1) * d} ${z + (corner >> 2) * h}`),
    ...faces.map((face) => `f ${face.map((corner) => 8 * part + corner + 1).join(" ")}`),
  ]).join("\n") + "\n");
}

// A cap with two lugs under the rim of a neck with two gaps: it comes off with a quarter turn, seen only by a close look.
function twistLock() {
  const n = 48, turn = 2 * Math.PI;
  const near = (a, at, wide) => { const d = (((a - at) % (turn / 2)) + turn / 2) % (turn / 2); return Math.min(d, turn / 2 - d) < wide; };
  const ring = (r, z) => Array.from({ length: n }, (_, i) => { const a = i / n * turn; return [r(a) * Math.cos(a), r(a) * Math.sin(a), z]; });
  const square = (half) => (a) => half / Math.max(Math.abs(Math.cos(a)), Math.abs(Math.sin(a)));
  const key = (a) => near(a, 0, 0.25) ? 14 : 10, gap = (a) => near(a, turn / 4, 0.35) ? 14.5 : 10.5;
  let text = "", at = 0;
  const solid = (name, rings, faces) => {
    text += `o ${name}\n${rings.flat().map((v) => `v ${v.map((c) => c.toFixed(4)).join(" ")}`).join("\n")}\n`;
    text += faces.map((f) => `f ${f.map((i) => i + at + 1).join(" ")}\n`).join("");
    at += rings.length * n;
  };
  const wall = (a, b) => Array.from({ length: n }, (_, i) => { const j = (i + 1) % n; return [a * n + i, a * n + j, b * n + j, b * n + i]; });
  solid("Neck", [ring(square(20), 0), ring(square(20), 30), ring(gap, 30), ring(gap, 20), ring(() => 14.5, 20), ring(() => 14.5, 0)],
    [0, 1, 2, 3, 4, 5].flatMap((k) => wall(k, (k + 1) % 6)));
  const round = Array.from({ length: n }, (_, i) => i);
  solid("Plug", [ring(() => 8, 12), ring(key, 12), ring(key, 19.5), ring(() => 10, 19.5), ring(() => 10, 30.5), ring(() => 24, 30.5), ring(() => 24, 36)],
    [[...round].reverse(), ...[0, 1, 2, 3, 4, 5].flatMap((k) => wall(k, k + 1)), round.map((i) => 6 * n + i)]);
  return Buffer.from(text);
}

function wasmOutput(input, title, unit, up) {
  const titleBytes = Buffer.from(title);
  const data = Buffer.concat([titleBytes, input]);
  const address = runtime.room(data.length);
  new Uint8Array(runtime.memory.buffer, address, data.length).set(data);
  runtime.make(titleBytes.length, unit, up);
  return [0, 3, 4].map((slot) => Buffer.from(new Uint8Array(runtime.memory.buffer, runtime.out(slot), runtime.len(slot))));
}

const table = model([
  ["Top", 0, 0, 400, 800, 500, 20],
  ...[[20, 20], [740, 20], [20, 440], [740, 440]].map(([x, y], i) => [`Leg_${i + 1}`, x, y, 0, 40, 40, 400]),
]);
const cases = [
  { title: "Five-part table", input: table, unit: 0, up: 0, flags: [], parts: 5 },
  {
    title: "Two stacked parts",
    input: model([["Base", 0, 0, 0, 6, 5, 1], ["Cap", 2, 1, 1, 2, 2, 1]]),
    unit: 25.4, up: 2, flags: ["--unit", "in", "--up", "z"], parts: 2,
  },
  { title: "Twist lock", input: twistLock(), unit: 0, up: 0, flags: [], parts: 2, turns: true },
  { title: "Single part", input: model([["Only", 0, 0, 0, 30, 20, 10]]), unit: 0, up: 0, flags: [] },
];
const directory = mkdtempSync(join(tmpdir(), "anymanual-web-parity-"));
const inputPath = join(directory, "model.obj");
const outputs = ["json", "pdf", "html"].map((extension) => join(directory, `manual.${extension}`));
try {
  for (const { title, input, unit, up, flags, parts, turns } of cases) {
    writeFileSync(inputPath, input);
    const result = spawnSync(binary, [inputPath, "--title", title, ...flags, ...outputs.flatMap((path) => ["-o", path])], {
      encoding: "utf8", timeout: 20000,
    });
    if (result.error) throw result.error;
    const [plan, pdf, html] = wasmOutput(input, title, unit, up);
    if (parts === undefined) {
      assert.equal(result.status, 2, result.stderr);
      const error = JSON.parse(plan).error;
      assert.ok(error && result.stderr.trim().endsWith(error), result.stderr);
      assert.equal(pdf.length + html.length, 0, title);
      continue;
    }
    assert.equal(result.status, 0, result.stderr);
    assert.equal(JSON.parse(plan).parts, parts, title);
    if (turns) assert.ok(JSON.parse(plan).steps[0].put[0].turn, `${title}: ${plan}`);
    for (const [i, data] of [plan, pdf, html].entries()) {
      assert.ok(data.equals(readFileSync(outputs[i])), `${title}: ${outputs[i]} differs`);
      unlinkSync(outputs[i]);
    }
  }
} finally {
  for (const path of [inputPath, ...outputs]) {
    if (existsSync(path)) unlinkSync(path);
  }
  rmdirSync(directory);
}
console.log(`Native CLI and WASM matched for all ${cases.length} model cases, including PDF and HTML.`);
