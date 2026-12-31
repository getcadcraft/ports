// MC_APP=<modelcraft-0.17.0>/app node o_meshunit.mjs <out.json>
// io/mesh-unit.js and usd-up-mc.js (0.17.0, the pure parts): cleanUnit, unitFor over every kind and choice (and junk), perMeter, gltfUnit, UNIT_WORD / UNIT_AMF,
// cleanUp and usdUpFor over every format and setting (and junk). usd-up-mc.js reads the page's i18n; it is imported with the echo stub of the catalog.
import fs from 'node:fs';
import path from 'node:path';
import os from 'node:os';
import { pathToFileURL } from 'node:url';
const APP = path.resolve((process.env.MC_APP || './app'));
const U = await import(pathToFileURL(path.join(APP, 'io/mesh-unit.js')).href);
// usd-up-mc.js imports ./i18n.js: copy it with that import pointed at a stub (t, has)
const dir = fs.mkdtempSync(path.join(process.env.MC_TMP || os.tmpdir(), 'usd-'));
fs.writeFileSync(path.join(dir, 'i18n.mjs'), 'export const t = (k) => k; export const has = () => false;\n');
fs.writeFileSync(path.join(dir, 'usd.mjs'), fs.readFileSync(path.join(APP, 'usd-up-mc.js'), 'utf8').replace("'./i18n.js'", "'./i18n.mjs'"));
const X = await import(pathToFileURL(path.join(dir, 'usd.mjs')).href);
const junk = ['', 'AUTO', 'cm', 'in ', undefined, null, 5, 'mm'];
const kinds = ['stl', 'obj', 'wrl', 'amf', '3mf', 'ply', 'dae', 'glb', 'x'];
const out = {
  choices: U.UNIT_CHOICES, table: U.UNIT_TABLE, word: U.UNIT_WORD, amf: U.UNIT_AMF,
  clean: [...U.UNIT_CHOICES, ...junk].map((v) => [v ?? '@undef', U.cleanUnit(v)]),
  unitFor: kinds.flatMap((k) => [...U.UNIT_CHOICES, 'junk'].map((c) => [k, c, U.unitFor(k, c)])),
  perMeter: ['mm', 'm', 'in', 'x', ''].map((u) => [u, U.perMeter(u)]),
  gltf: ['mm', 'm', 'in', '', 'x'].map((v) => [v, U.gltfUnit(v)]),
  upSettings: X.UP_SETTINGS,
  cleanUp: ['auto', 'y', 'z', 'Y', '', 'x'].map((v) => [v, X.cleanUp(v)]),
  upFor: ['usdz', 'usda', 'usdc', 'x'].flatMap((f) => ['auto', 'y', 'z', 'junk'].map((s) => [f, s, X.usdUpFor(f, s)])),
};
fs.rmSync(dir, { recursive: true, force: true });
fs.writeFileSync(process.argv[2], JSON.stringify(out));
