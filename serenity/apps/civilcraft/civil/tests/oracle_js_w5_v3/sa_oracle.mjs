// APP=<0.17.0 app folder> node --import ../oracle_js_w4_v4/loader.mjs sa_oracle.mjs > ../data/solar_agent_oracle.json   (APP defaults to ./app; run from tests/oracle_js_w5_v3)
// solar-agent.js solarTools(app): the four definitions and a scripted session in m and ft on a Project: every tool run, the refusals (code, text, next),
// the saved arrays after each edit; the ground points are set at the step marked `ground`.
import { resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import { readFileSync } from 'node:fs';
const APP = resolve(process.env.APP || './app');
const imp = (f) => import(pathToFileURL(resolve(APP, f)).href);
const I = await imp('i18n.js'); I.init({ strings: JSON.parse(readFileSync(resolve(APP, 'lang/en.json'), 'utf8')) });
const PJ = await imp('project.js'), SA = await imp('solar-agent.js');
const enc = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? '$' + (Number.isNaN(x) ? 'NaN' : x > 0 ? 'Inf' : '-Inf') : x === undefined ? null : x)));
const out = { defs: null, sessions: {} };
for (const units of ['m', 'ft']) {
  const K = units === 'm' ? 1 : 3.28084;
  const p = new PJ.Project();
  p.state.units = units;
  p.state.parcels = [{ id: 'r1', name: 'Lot', pts: [{ x: 10 * K, y: 10 * K }, { x: 90 * K, y: 10 * K }, { x: 90 * K, y: 70 * K }, { x: 10 * K, y: 70 * K }] }];
  p.h.reset(p.state);
  let changed = 0;
  const app = { project: () => p, changed: () => { changed++; } };
  const tools = SA.solarTools(app);
  if (!out.defs) out.defs = enc(tools.map(({ run, ...d }) => d));
  const steps = [];
  const run = (name, args) => {
    const t = tools.find((x) => x.name === name);
    let r;
    try { r = { ok: true, r: enc(t.run(args)) }; } catch (e) { r = { ok: false, error: String(e.message), code: e.code ?? null, next: e.next ?? null, retry: e.retry ?? null }; }
    steps.push({ name, args, ...r, solar: enc(p.state.solar ?? null), changed, seq: p.state.seq });
  };
  const ground = () => { const pts = []; let n = 1; for (let x = 0; x <= 100; x += 10) for (let y = 0; y <= 80; y += 10) pts.push({ n: String(n++), x: x * K, y: y * K, z: 100 + (0.08 * x + 0.03 * y + 1.5 * Math.sin(x / 15)) * K, d: 'G' }); p.setPoints(pts, 'ground'); steps.push({ ground: true }); };
  const poly = [{ x: 15 * K, y: 15 * K }, { x: 85 * K, y: 15 * K }, { x: 85 * K, y: 60 * K }, { x: 15 * K, y: 60 * K }];
  const at = { latitude: 45, longitude: -100 };
  run('solar_list', {});
  run('solar_plan', {});
  run('solar_plan', { region: { kind: 'poly', pts: poly.slice(0, 2) }, ...at });
  run('solar_plan', { region: { kind: 'poly', pts: poly }, ...at });
  run('solar_yield', { region: { kind: 'poly', pts: poly }, ...at });
  run('solar_save', { region: { kind: 'poly', pts: poly }, ...at });
  run('solar_plan', { id: 'sa9' });
  ground();
  run('solar_plan', { region: { kind: 'poly', pts: poly } });
  run('solar_plan', { region: { kind: 'poly', pts: poly }, ...at, module: { wp: 0 } });
  run('solar_plan', { region: { kind: 'parcel', ref: 'zz' }, ...at });
  run('solar_plan', { region: { kind: 'poly', pts: poly }, ...at, options: { setback: 3 * K, maxSlope: 15 } });
  run('solar_plan', { region: { kind: 'parcel', ref: 'r1' }, ...at, options: { tilt: 30, perRow: 4, stack: 2, orient: 'portrait', maxSlope: 6 }, keep: ['q'] });
  run('solar_plan', { region: { kind: 'poly', pts: poly }, latitude: 78, longitude: 15 });
  run('solar_plan', { region: { kind: 'poly', pts: poly }, ...at, options: { setback: 200 * K } });
  run('solar_yield', { region: { kind: 'poly', pts: poly }, ...at, options: { setback: 200 * K } });
  run('solar_yield', { region: { kind: 'poly', pts: poly }, ...at });
  run('solar_yield', { region: { kind: 'parcel', ref: 'r1' }, ...at, ground: 'eg', options: { tilt: 20 } });
  run('solar_plan', { region: { kind: 'poly', pts: poly }, ...at, ground: 'fg' });
  run('solar_save', { name: 'North field', region: { kind: 'poly', pts: poly }, ...at });
  run('solar_save', { name: 'Lot', region: { kind: 'parcel', ref: 'r1' }, ...at, options: { tilt: 20 } });
  run('solar_list', {});
  run('solar_plan', { id: 'sa1' });
  run('solar_save', { id: 'sa1', name: 'North field 2', options: { tilt: 35 }, longitude: -101 });
  run('solar_yield', { id: 'sa1' });
  run('solar_save', { id: 'nope' });
  run('solar_save', { region: { kind: 'poly', pts: poly }, latitude: 'x' });
  run('solar_list', {});
  out.sessions[units] = steps;
}
console.log(JSON.stringify(out));
