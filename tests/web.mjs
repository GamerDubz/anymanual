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
  { title: "Single part", input: model([["Only", 0, 0, 0, 30, 20, 10]]), unit: 0, up: 0, flags: [] },
];
const directory = mkdtempSync(join(tmpdir(), "anymanual-web-parity-"));
const inputPath = join(directory, "model.obj");
const outputs = ["json", "pdf", "html"].map((extension) => join(directory, `manual.${extension}`));
try {
  for (const { title, input, unit, up, flags, parts } of cases) {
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
