// node bench/bench.mjs [--runs 9] [--binary FILE] [--wasm FILE] [--save]
import { fetched, give, readFileSync, run } from "./harness.mjs";

// Printer models from Cura 5.4.0 (LGPL-3.0), fetched from its repository.
const cura = (name, file, hash) => fetched(name, `https://raw.githubusercontent.com/Ultimaker/Cura/5.4.0/resources/meshes/${file}`, hash);
const voron = await cura("voron2_350_bed.3mf", "voron2_350_bed.3mf", "5a803c81c614c014fc17f1c95c0ba67a6e9c3218");
await cura("weedo_x40.3mf", "weedo_x40.3mf", "d33facda81127ac2c032ceb5d669eff2642bb420");
await cura("atom3.3mf", "Atom%203%20lite%20bed.3mf", "d7a3b69c3ce0162c6370f576f6868eeadc4df00d");

const title = Buffer.from("Voron");
const payload = Buffer.concat([title, readFileSync(voron)]);
const manual = (engine) => (give(engine, payload), engine.make(title.length, 0, 0), 5);

await run("anymanual", [
  { name: "Voron 2 350, whole manual", args: ["voron2_350_bed.3mf", "-o", "manual.json", "-o", "manual.pdf", "-o", "manual.html"], writes: ["manual.json", "manual.pdf", "manual.html"], wasm: manual },
  { name: "Voron 2 350, plan only", args: ["voron2_350_bed.3mf", "-o", "plan.json"], writes: ["plan.json"] },
  { name: "Weedo X40, plan only", args: ["weedo_x40.3mf", "-o", "plan.json"], writes: ["plan.json"] },
  { name: "Atom 3 Lite, plan only", args: ["atom3.3mf", "-o", "plan.json"], writes: ["plan.json"] },
]);
