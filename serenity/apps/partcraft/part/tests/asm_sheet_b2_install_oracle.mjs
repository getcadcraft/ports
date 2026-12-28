// The Node oracle for the sheet-mesh.js installers of FP19 slice b2 (sheetgusset, sheetjog, sheetbend, ...): reads the parts
// of tests/fixtures/sheet_b2_parts.json (built in JS, see asm_sheet_b2_parts.mjs), rebuilds each with the app's kernel.js
// on the real manifold-3d 3.5.4 wasm, and prints the FNV-1a 64 hash of the rebuild as tests/sheet_b2_install_oracle.rs
// compares it ({ results (without lineage `lost`), sheetmetal, stats (rounded), faces: sorted name|type }), or with a
// case name as third argument that case's summary:
//   node tests/asm_sheet_b2_install_oracle.mjs <app dir> <path to manifold-3d/manifold.js> [case]
// The language catalogs are the Rust crate's own, so messages match cc_part::i18n::t at this tree. The rebuild runs
// kernel.js's one-at-a-time tool path (`batch: false`), which is the path the Rust kernel implements; the batched
// path orders the triangles of a multi-tool feature differently without changing its geometry. The hash leaves out
// what the solid libraries decide differently for a mitred union (vertex and triangle order, the unnamed mitre
// face's triangles landing on the arc surfaces in different pieces, the last bit of the volume, the order of the
// faces, a one-segment edge sliver): volume, area, tris, bodies, bbox and face count are rounded/order-free, and the
// face names and types are a sorted set.
import { readFileSync } from 'node:fs';
const appArg = process.argv[2];
const manArg = process.argv[3];
if (!appArg || !manArg) {
  console.error('usage: node asm_sheet_b2_install_oracle.mjs <app dir> <manifold-3d/manifold.js>');
  process.exit(2);
}
const appDir = new URL(appArg.endsWith('/') ? appArg : appArg + '/', 'file:///');
const manUrl = manArg.startsWith('/') ? new URL('file://' + manArg).href : manArg;
const langDir = new URL('../lang/', import.meta.url);
const I18N = await import(new URL('i18n.js', appDir).href);
const json05 = JSON.parse(readFileSync(new URL('en.json', langDir), 'utf8'));
const json014 = JSON.parse(readFileSync(new URL('0.14.0/en.json', langDir), 'utf8'));
I18N.init({ locale: 'en', strings: { ...json014, ...json05 } });
const fnv = (s) => {
  let h = 0xcbf29ce484222325n;
  for (const b of Buffer.from(s, 'utf8')) { h ^= BigInt(b); h = BigInt.asUintN(64, h * 0x100000001b3n); }
  return h.toString(16).padStart(16, '0');
};

const wasmMod = (await import(manUrl)).default;
const wasm = await wasmMod();
wasm.setup();
const K = await import(new URL('kernel.js', appDir).href);
const fixture = JSON.parse(readFileSync(new URL('./fixtures/sheet_b2_parts.json', import.meta.url), 'utf8'));

const out = {};
for (const c of fixture.cases) {
  const r = K.regenerate(c.part, wasm, { batch: false });
  const results = Object.fromEntries([...r.results].map(([k, v]) => { const { lost, ...rest } = v; return [k, rest]; }));
  const r6 = (x) => +x.toFixed(6);
  // a `loose` case unions two sweeps whose triangulation the two solid libraries cut differently (same volume, area,
  // bbox and face names): its hash leaves the triangle count and the face-piece count out and compares the face names as
  // a set
  const loose = !!c.loose;
  // `geom` (a bend or jog: the one-hair stubs that join the bent strip to the sheet are slivers the two solid libraries
  // resolve differently): the volume (1 digit), bodies and bbox (3 digits) are compared, no face names or counts
  const geom = c.loose === 'geom';
  const g4 = (x) => +x.toFixed(3);
  const st = r.stats ? (geom ? {
    volume: +r.stats.volume.toFixed(1), bodies: r.stats.bodies,
    bbox: { min: r.stats.bbox.min.map(g4), max: r.stats.bbox.max.map(g4) },
  } : loose ? {
    volume: r6(r.stats.volume), area: r6(r.stats.area), bodies: r.stats.bodies,
    bbox: { min: r.stats.bbox.min.map(r6), max: r.stats.bbox.max.map(r6) },
  } : {
    volume: r6(r.stats.volume), area: r6(r.stats.area), tris: r.stats.tris, bodies: r.stats.bodies,
    bbox: { min: r.stats.bbox.min.map(r6), max: r.stats.bbox.max.map(r6) }, faces: r.stats.faces,
  }) : null;
  let faces = (r.faces || []).map((f) => f.name + '|' + f.type).sort();
  if (geom) faces = [];
  else if (loose) faces = [...new Set(faces)].sort();
  const o = { results, sheetmetal: Object.fromEntries(r.sheetmetal), stats: st, faces };
  out[c.name] = fnv(JSON.stringify(o));
}
if (process.argv[4]) {   // a case's summary, for finding a difference
  const c = fixture.cases.find((x) => x.name === process.argv[4]);
  const r = K.regenerate(c.part, wasm, { batch: false });
  console.log(JSON.stringify({ results: Object.fromEntries(r.results), stats: r.stats, faces: (r.faces || []).map((f) => f.name + '|' + f.type), sheetmetal: Object.fromEntries(r.sheetmetal) }));
} else console.log(JSON.stringify(out, null, 1));
