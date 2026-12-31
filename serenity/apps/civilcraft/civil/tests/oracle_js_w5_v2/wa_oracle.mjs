// APP=<0.17.0 app folder> node --import ../oracle_js_w4_v4/loader.mjs wa_oracle.mjs > ../data/water_agent_oracle.json   (APP defaults to ./app; run from tests/oracle_js_w5_v2)
// water-agent.js waterTools(app): the seven definitions (as the JS makes them) and a scripted session on a Project in m and ft: every tool run,
// including the refusals, with its result or its error text, and the project's water network after each edit.
import { resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import { readFileSync } from 'node:fs';
const APP = resolve(process.env.APP || './app');
const imp = (f) => import(pathToFileURL(resolve(APP, f)).href);
const I = await imp('i18n.js'); I.init({ strings: JSON.parse(readFileSync(resolve(APP, 'lang/en.json'), 'utf8')) });
const PJ = await imp('project.js'), WA = await imp('water-agent.js');
const enc = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? '$' + (Number.isNaN(x) ? 'NaN' : x > 0 ? 'Inf' : '-Inf') : x === undefined ? null : x)));
const out = { defs: null, sessions: {} };
for (const units of ['ft', 'm']) {
  const p = new PJ.Project();
  p.state.units = units; p.h.reset(p.state);
  const K = units === 'm' ? 1 : 3.28084;
  let changed = 0;
  const app = { project: () => p, groundAt: (x, y) => (x > 1500 * K ? null : 100 + 0.01 * x + 0.005 * y), changed: () => { changed++; } };
  const tools = WA.waterTools(app);
  if (!out.defs) out.defs = enc(tools.map(({ run, ...d }) => d));
  const call = (name, args) => { const t = tools.find((x) => x.name === name); try { return { ok: true, r: enc(t.run(args)) }; } catch (e) { return { ok: false, error: String(e.message) }; } };
  const steps = [];
  const D = units === 'm' ? 1 : 1;
  const run = (name, args) => { const r = call(name, args); steps.push({ name, args, ...r, water: enc(p.state.water ?? null), changed, seq: p.state.seq }); };
  run('water_describe', {});
  run('water_solve', {});
  run('water_fittings', {});
  run('water_build', {});
  run('water_build', { nodes: [{ id: 'R1', kind: 'reservoir', x: 0, y: 0, head: 160 * K }, { id: 'J1', x: 300 * K, y: 0, demand: 50 }, { id: 'J2', x: 600 * K, y: 100 * K, demand: 120, z: 98 * K }, { id: 'J3', x: 900 * K, y: 100 * K, demand: 80 }, { id: 'T1', kind: 'tank', x: 1000 * K, y: 300 * K, level: 10, minLevel: 2, maxLevel: 20, diameter: 40 * K }, { x: 2000 * K, y: 0, demand: 5 }],
    links: [{ id: 'P1', a: 'R1', b: 'J1', d: 12 * (units === 'm' ? 25.4 : 1) }, { id: 'P2', a: 'J1', b: 'J2', d: 8 * (units === 'm' ? 25.4 : 1), c: 120 }, { id: 'P3', a: 'J2', b: 'J3', d: 8 * (units === 'm' ? 25.4 : 1), length: 400 * K }, { a: 'J3', b: 'T1', d: 6 * (units === 'm' ? 25.4 : 1), minor: 2 }, { a: 'J1', b: 'J3', d: 6 * (units === 'm' ? 25.4 : 1), status: 'closed', check: true }] });
  run('water_build', { nodes: [{ id: 'J1', x: 1, y: 1 }] });
  run('water_build', { links: [{ id: 'PX', a: 'J1', b: 'NOPE' }] });
  run('water_describe', {});
  run('water_solve', {});
  run('water_solve', { demandMultiplier: 2.5 });
  run('water_solve', { demandMultiplier: 0 });
  run('water_fire_flow', { node: 'J2', flow: 500 });
  run('water_fire_flow', { node: 'J3', residual: units === 'm' ? 200 : 30 });
  run('water_fire_flow', { node: 'R1' });
  run('water_fire_flow', { node: 'NOPE', flow: 10 });
  run('water_fittings', {});
  run('water_fitting_add', { kind: 'hydrant', node: 'J2' });
  run('water_fitting_add', { kind: 'valve', pipe: 'P2', t: 0.25, name: 'V1' });
  run('water_fitting_add', { kind: 'meter', node: 'J1' });
  run('water_fitting_add', { kind: 'hydrant', pipe: 'P1' });
  run('water_fitting_add', { kind: 'valve' });
  run('water_fitting_add', { kind: 'valve', node: 'NOPE' });
  run('water_fitting_add', { kind: 'valve', pipe: 'NOPE' });
  run('water_fitting_add', { kind: 'blowoff', pipe: 'P3', name: 'x'.repeat(80) });
  run('water_fittings', {});
  run('water_inp', {});
  const inp = steps[steps.length - 1].r?.text;
  run('water_inp', { text: inp });
  run('water_inp', { text: 'garbage' });
  run('water_inp', { text: (inp || '').replace(/GPM|LPS/, units === 'm' ? 'GPM' : 'LPS') });
  run('water_describe', {});
  out.sessions[units] = steps;
}
console.log(JSON.stringify(out));
