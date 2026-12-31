// APP=<0.17.0 app folder> node --import ../oracle_js_w4_v4/loader.mjs si_oracle.mjs > ../data/project_standin_oracle.json   (APP defaults to ./app; run from tests/oracle_js_w5_v2)
// project.js standInCorridors on a project with no existing ground: a road with a design profile (the mean of its PVIs), a second corridor on it,
// a road without a profile (level at 0), a railway built as a track, a broken alignment and one whose corridor is off; units m and ft; and a project
// WITH ground (no stand-in at all).
import { resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import { readFileSync } from 'node:fs';
const APP = resolve(process.env.APP || './app');
const imp = (f) => import(pathToFileURL(resolve(APP, f)).href);
const I = await imp('i18n.js'); I.init({ strings: JSON.parse(readFileSync(resolve(APP, 'lang/en.json'), 'utf8')) });
const PJ = await imp('project.js'), RL = await imp('rail.js');
const sum = (a, f) => a.reduce((s, q) => s + f(q), 0);
const pts = (a) => ({ n: a.length, sx: sum(a, (q) => q.x), sy: sum(a, (q) => q.y), sz: sum(a, (q) => q.z) });
const out = {};
for (const units of ['m', 'ft']) {
  const p = new PJ.Project();
  const s = p.state; s.units = units;
  const K = units === 'm' ? 1 : 3.28084;
  const al = (id, name, pis, pv, extra = {}) => ({ id, name, pis, start: 0, pvis: pv, ...extra });
  const rail = { ...RL.railDefaults(units), on: true };
  s.alignments = [
    al('a1', 'Main line', [{ x: 0, y: 0 }, { x: 300 * K, y: 0 }, { x: 500 * K, y: 100 * K, r: 400 * K }, { x: 700 * K, y: 300 * K }], [{ sta: 0, z: 100 }, { sta: 760 * K, z: 104 }], { rail, design: { speed: units === 'm' ? 120 : 75, unit: units === 'm' ? 'km/h' : 'mph' }, corridor: { on: true } }),
    al('a2', 'Road', [{ x: 0, y: 200 * K }, { x: 400 * K, y: 200 * K }], [{ sta: 0, z: 100 }, { sta: 200 * K, z: 103.337 }, { sta: 400 * K, z: 101 }], { corridor: { on: true }, corridors: [{ id: 'cr1', on: true, name: 'Second', lane: 4 * K }, { id: 'cr2', on: false }] }),
    al('a3', 'No profile', [{ x: 0, y: 400 * K }, { x: 300 * K, y: 400 * K }], [], { corridor: { on: true, shoulder: 2 * K } }),
    al('a4', 'Broken', [{ x: 0, y: 0 }], [], { corridor: { on: true } }),
    al('a5', 'Off', [{ x: 0, y: 600 * K }, { x: 300 * K, y: 600 * K }], [{ sta: 0, z: 10 }, { sta: 300 * K, z: 12 }], { corridor: { on: false } }),
  ];
  p.h.reset(s);
  const summarise = (r) => ({ id: r.id, alignment: r.alignment ?? null, kind: r.kind, name: r.name, problems: r.problems, standIn: r.standIn, warnings: r.warnings, from: r.from, to: r.to,
    sections: r.sections.map((q) => ({ sta: q.sta, L: pts(q.det ? q.det.L : q.L), R: pts(q.det ? q.det.R : q.R), track: q.track ? { E: q.track.E, hL: q.track.hL, hR: q.track.hR, z0: q.track.z0 } : null })),
    lines: Object.entries(r.lines).map(([k, v]) => ({ k, ...pts(v) })), rail: r.rail ? { quantities: r.rail.quantities, units: r.rail.units, stations: r.rail.plan.stations } : null });
  out[units] = { standIn: p.standInCorridors().map(summarise) };
  // with ground: survey points
  const g = []; let n = 1; for (let x = 0; x <= 400; x += 50) for (let y = 0; y <= 400; y += 50) g.push({ n: String(n++), x: x * K, y: y * K, z: 99 + (x + y) / 100, d: 'G' });
  p.setPoints(g, 'ground');
  out[units].withGround = p.standInCorridors().length;
}
console.log(JSON.stringify(out, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? '$' + (Number.isNaN(v) ? 'NaN' : v > 0 ? 'Inf' : '-Inf') : v)));
