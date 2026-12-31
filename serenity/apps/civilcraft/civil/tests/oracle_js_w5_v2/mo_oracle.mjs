// APP=<0.17.0 app folder> node --import ../oracle_js_w4_v4/loader.mjs mo_oracle.mjs > ../data/massopt_agent_oracle.json   (run from tests/oracle_js_w5_v2)
// massopt-agent.js massOptTools(app): the three definitions and a scripted session (m and ft): read an options file, place options on parcels
// (a lot with setbacks, a lot with none, one whose setbacks leave nothing, an unknown parcel / option), the envelope for BimCraft; each result or error (code, text, next).
import { resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import { readFileSync } from 'node:fs';
const APP = resolve(process.env.APP || './app');
const imp = (f) => import(pathToFileURL(resolve(APP, f)).href);
const I = await imp('i18n.js'); I.init({ strings: JSON.parse(readFileSync(resolve(APP, 'lang/en.json'), 'utf8')) });
const PJ = await imp('project.js'), MA = await imp('massopt-agent.js');
const enc = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? '$' + (Number.isNaN(x) ? 'NaN' : x > 0 ? 'Inf' : '-Inf') : x === undefined ? null : x)));
const rect = (x, y, w, h) => [{ x, y }, { x: x + w, y }, { x: x + w, y: y + h }, { x, y: y + h }];
const file = (masses, extra = {}) => JSON.stringify({ format: 'cadcraft-massing-options', version: 1, units: 'mm', program: [{ name: 'Bedroom', count: 3, area_m2: 12, ground: false }, { name: '', count: 1 }, { name: 'Hall', count: 'x', area_m2: 1e9, ground: true }], masses, ...extra });
const good = file([{ key: 'bar', name: 'Bar', pts: rect(500000, -90000, 40000, 12000), floors: 3, floorHeight: 3000, use: 'Apartments' }, { key: 'tower', name: 'Tower', pts: rect(0, 0, 16000, 16000), floors: 12, floorHeight: 3000 }, { key: 'big', name: 'Too big', pts: rect(0, 0, 95000, 50000), floors: 2, floorHeight: 3000 }, { key: 'bow', name: 'Bow', pts: [{ x: 0, y: 0 }, { x: 10000, y: 10000 }, { x: 10000, y: 0 }, { x: 0, y: 10000 }], floors: 2, floorHeight: 3000 }]);
const emptyF = file([]), inchF = file([{ key: 'a', name: 'A', pts: rect(0, 0, 10, 10), floors: 1, floorHeight: 3000 }], { units: 'in' });
const TAG = { [good]: '$GOOD', [emptyF]: '$EMPTY', [inchF]: '$INCH' };
const out = { defs: null, sessions: {} };
for (const units of ['m', 'ft']) {
  const p = new PJ.Project();
  const K = units === 'm' ? 1 : 3.28084;
  p.state.units = units;
  p.state.parcels = [{ id: 'r1', name: 'North lot', pts: rect(1000 * K, 2000 * K, 100 * K, 60 * K) }, { id: 'r2', name: 'Free lot', pts: rect(0, 0, 80 * K, 50 * K) }, { id: 'r3', name: 'Thin', pts: rect(0, 500 * K, 8 * K, 8 * K) }, { id: 'bad id', pts: rect(0, 0, 1, 1) }];
  p.state.zoning = [{ parcel: 'r1', front: 5 * K, side: 5 * K, rear: 5 * K, coverage: 0.6, far: 2 }, { parcel: 'r3', front: 6 * K, side: 6 * K, rear: 6 * K }];
  p.h.reset(p.state);
  let changed = 0;
  const app = { project: () => p, changed: () => { changed++; } };
  const tools = MA.massOptTools(app);
  if (!out.defs) out.defs = enc(tools.map(({ run, ...d }) => d));
  const steps = [];
  const run = (name, args) => {
    const t = tools.find((x) => x.name === name);
    let r;
    try { r = { ok: true, r: enc(t.run(args)) }; } catch (e) { r = { ok: false, error: String(e.message), code: e.code ?? null, next: e.next ?? null, retry: e.retry ?? null }; }
    steps.push({ name, args: { ...args, text: TAG[args.text] ?? args.text }, ...r, masses: enc(p.state.masses ?? null), changed, seq: p.state.seq });
  };
  run('massing_options_read', { text: good });
  run('massing_options_read', { text: 'not json' });
  run('massing_options_read', { text: JSON.stringify({ format: 'x' }) });
  run('massing_options_read', { text: emptyF });
  run('massing_options_read', { text: inchF });
  run('massing_options_place', { text: good, option: 'bar', parcel: 'r1' });
  run('massing_options_place', { text: good, option: 'big', parcel: 'r1' });
  run('massing_options_place', { text: good, option: 'tower', parcel: 'r2' });
  run('massing_options_place', { text: good, option: 'tower', parcel: 'r3' });
  run('massing_options_place', { text: good, option: 'nope', parcel: 'r1' });
  run('massing_options_place', { text: good, option: 'bar', parcel: 'zz' });
  run('massing_options_place', { text: 'x', option: 'bar', parcel: 'r1' });
  run('massing_options_place', { text: good, option: 'bar', parcel: 'bad id' });
  run('massing_envelope', { parcel: 'r1' });
  run('massing_envelope', { parcel: 'r2' });
  run('massing_envelope', { parcel: 'r3' });
  run('massing_envelope', { parcel: 'zz' });
  out.sessions[units] = steps;
}
console.log(JSON.stringify(out));
