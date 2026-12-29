// Node oracle for plan-cad.js (BimCraft 0.17.0): grayRgb, rgbInt, hexInt, endVars, endBlocks. plan-cad.js imports the DWG writer and the
// plan drawing modules, so the oracle cuts those helpers out of the unchanged source into a scratch file (with endShape from dim-ends.js).
//   node tests/fp20_b2_plan_cad_oracle.mjs <out-dir> <scratch-dir> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs'; import { pathToFileURL } from 'node:url';
import { clean } from './wall_e_common.mjs';
const out = process.argv[2], scratch = path.resolve(process.argv[3]), REL = path.resolve(process.argv[4]);
const APP = path.join(REL, 'app');
const lines = fs.readFileSync(path.join(APP, 'plan-cad.js'), 'utf8').split('\n');
const at = (re) => lines.findIndex((l) => re.test(l));
const g0 = at(/^const grayRgb/), g1 = at(/^const hexInt/), e0 = at(/^const END_BLOCK/), e1 = at(/^\/\*\* The model being built/);
const u0 = at(/^const unturned/), t0 = at(/^function turnedInPlace/), t1 = lines.findIndex((l, i) => i > t0 && l === '}'), p0 = at(/^function phasedScene/);
const body = [`import { phaseSceneOf } from '${pathToFileURL(path.join(APP, 'phase-scene.js')).href}';`, `import { endShape } from '${pathToFileURL(path.join(APP, 'dim-ends.js')).href}';`, ...lines.slice(g0, g1 + 1), ...lines.slice(e0, e1 - 1), lines[u0], ...lines.slice(t0, t1 + 1), ...lines.slice(p0, p0 + 4), 'export { grayRgb, rgbInt, hexInt, endVars, endBlocks, unturned, turnedInPlace, phasedScene };'].join('\n');
const copy = path.join(scratch, 'plan-cad-x.mjs'); fs.writeFileSync(copy, body);
const M = await import(pathToFileURL(copy).href);
const rec = { gray: [], rgb: [], hex: [], vars: [], blocks: [] };
for (const g of [0, 1, 0.5, 0.75, 0.55, 0.6, 0.25, 0.999, 1.0004, -1, 2, 0.001, 0.002, 0.00196, 1e9, -1e9, Infinity, -Infinity, NaN, 0.5019607, 0.5039216, 1 / 3, 2 / 3]) rec.gray.push({ g: String(g), v: M.grayRgb(g) });
for (const c of [[0, 0, 0], [1, 1, 1], [0.5, 0.25, 0.75], [0.2, 0.4, 0.6], [1, 0, 0], [0, 1, 0], [0, 0, 1], [0.001, 0.002, 0.003], [1.5, 0, 0], [2, 2, 2], [-0.5, 0.5, 0.5], [0.9999, 0.0001, 0.5], [1 / 3, 2 / 3, 0.1], [300, 0, 0], [0.7490196, 0.7490196, 0.7490196]]) rec.rgb.push({ c, v: M.rgbInt(c) });
for (const s of ['#000000', '#FFFFFF', '#ffffff', '#a1B2c3', '#12345', '#1234567', '123456', '#12345g', '', ' #123456', '#123456 ', '#12\n345', 'red', '#00ff00', '#7f7f7f', '#0000ff']) rec.hex.push({ s, v: M.hexInt(s) });
for (const k of ['tick', 'arrow', 'open', 'dot', 'weird', '', 'TICK']) for (const size of [0, 1, 2.5, 3.2, 0.18]) rec.vars.push({ kind: k, size, v: clean(M.endVars({ kind: k, size })) });
for (const k of ['tick', 'arrow', 'open', 'dot', 'weird', '', 'TICK']) rec.blocks.push({ kind: k, v: clean(M.endBlocks({ kind: k })) });
rec.unturned = []; rec.placed = []; rec.phased = [];
for (const frame of [null, undefined, { angle: 0.5, x: 1 }, { angle: 0, moved: false, k: 'v' }, { angle: 'x' }, 0, { angle: 1 }]) for (const scene of [{ turn: 90 }, { turn: 0 }, {}, { turn: -33.5 }, { turn: 'a' }, { turn: 720 }]) rec.unturned.push({ frame: frame === undefined ? 'undef' : frame, scene, v: clean(M.unturned(frame, scene)) });
for (const b of [{ x0: 0, y0: 0, x1: 1000, y1: 800 }, { x0: -50, y0: 20, x1: 400, y1: 900.5 }]) for (const size of [{ w: 100, h: 50 }, { w: 1000, h: 800 }]) for (const turn of [0, 90, 45, -30, 180, 333.3]) for (const [ox, oy] of [[0, 0], [250, -40]]) rec.placed.push({ b, size, turn, ox, oy, v: clean(M.turnedInPlace(b, size, turn, ox, oy)) });
const wall = (guid, phase, x) => ({ guid, phase, poly: [[x, 0], [x + 100, 0], [x + 100, 100], [x, 100]], pieces: [[[x, 0], [x + 100, 0], [x + 100, 100], [x, 100]]] });
const scenes = [{ walls: [wall('a', 'new', 0), wall('b', 'existing', 300), wall('c', 'demolish', 600)], symbols: [{ guid: 's1', phase: 'existing' }, { phase: 'new' }] }, { walls: [wall('a', undefined, 0)], symbols: [] }, { walls: [] }, {}, { walls: [wall('a', 'new', 0), wall('b', 'existing', 300)] }];
for (const sc of scenes) for (const extra of [{}, { phaseView: 'new' }, { phaseView: 'existing', phasePale: true }, { phaseView: 'all', phasePale: true }, { phaseView: 'all' }, { screenPhase: { view: 'new', pale: true } }, { screenPhase: { view: 'demolish' }, phaseView: 'new' }, { phaseApplied: true, phaseView: 'new' }, { phaseView: 'zzz' }, { phaseView: 'existing', phasePale: 'yes' }]) { const scene = { ...sc, ...extra }; rec.phased.push({ scene, v: clean(M.phasedScene(scene)) }); }
rec.gray = rec.gray.map((r) => ({ ...r, v: r.v }));
fs.writeFileSync(path.join(out, 'fp20_b2_plan_cad_oracle.json'), JSON.stringify(rec));
console.log('bytes', fs.statSync(path.join(out, 'fp20_b2_plan_cad_oracle.json')).size, JSON.stringify(rec.gray.map((r) => r.v)), JSON.stringify(rec.rgb.map((r) => r.v)), JSON.stringify(rec.hex.map((r) => r.v)));
