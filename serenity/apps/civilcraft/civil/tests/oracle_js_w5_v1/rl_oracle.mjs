// APP=<0.17.0 app folder> node --import ../oracle_js_w4_v4/loader.mjs rl_oracle.mjs > ../data/project_rail_oracle.json   (APP defaults to ./app)
// project.js railAsm, railPlan, railTurnouts, allTurnouts and site3d.js siteInput's `turnouts` on a project with a railway (cant plan, design
// speed in mph and km/h) and a road that carries turnouts and a crossover, with and without a design profile.
import { resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import { readFileSync } from 'node:fs';
const APP = resolve(process.env.APP || './app');
const imp = (f) => import(pathToFileURL(resolve(APP, f)).href);
const I = await imp('i18n.js'); I.init({ strings: JSON.parse(readFileSync(resolve(APP, 'lang/en.json'), 'utf8')) });
const PJ = await imp('project.js'), S3 = await imp('site3d.js'), RL = await imp('rail.js');
const num = (v) => (Number.isFinite(v) ? v : 0);
const sumObj = (v) => (typeof v === 'number' ? num(v) : Array.isArray(v) ? v.reduce((a, x) => a + sumObj(x), 0) : v && typeof v === 'object' ? Object.values(v).reduce((a, x) => a + sumObj(x), 0) : 0);
const head = (a, n = 3) => ({ n: a.length, first: a.slice(0, n), last: a.slice(-n) });
const out = {};
for (const units of ['m', 'ft']) {
  const p = new PJ.Project();
  const s = p.state; s.units = units;
  const K = units === 'm' ? 1 : 3.28084;
  const al = (id, name, pis, z0, z1, L, extra = {}) => ({ id, name, pis, start: 0, pvis: z0 === null ? [] : [{ sta: 0, z: z0 }, { sta: L, z: z1 }], ...extra });
  const rail = { ...RL.railDefaults(units), on: true };
  s.alignments = [
    al('a1', 'Main line', [{ x: 0, y: 0 }, { x: 300 * K, y: 0 }, { x: 500 * K, y: 100 * K, r: 400 * K }, { x: 700 * K, y: 300 * K }], 100, 104, 760 * K, { rail, design: { speed: units === 'm' ? 120 : 75, unit: units === 'm' ? 'km/h' : 'mph' } }),
    al('a2', 'Road', [{ x: 0, y: 200 * K }, { x: 400 * K, y: 200 * K }], 100, 101, 400 * K),
    al('a3', 'No profile', [{ x: 0, y: 400 * K }, { x: 300 * K, y: 400 * K }], null, null, 0, { rail: { ...rail, minSpeed: 30 }, design: { speed: 50, unit: 'km/h' } }),
    al('a4', 'Broken', [{ x: 0, y: 0 }], null, null, 0, { rail }),
  ];
  s.geo = { turnouts: [
    { id: 't1', name: 'T1', alignment: 'a1', n: 9, gauge: 1.435, side: 'L', switchLength: 6.1, switchAngle: null, station: 60 * K },
    { id: 't2', name: 'T2', alignment: 'a1', n: 12, gauge: 1.435, side: 'R', switchLength: 6.1, switchAngle: null, station: 200 * K, show: 'no' },
    { id: 't3', name: 'C3', alignment: 'a2', n: 9, gauge: 1.435, side: 'L', switchLength: 6.1, switchAngle: null, station: 100 * K, spacing: 4.5 },
    { id: 't4', name: 'T4', alignment: 'a3', n: 9, gauge: 1.435, side: 'L', switchLength: 6.1, switchAngle: null, station: 20 * K },
    { id: 't5', name: 'T5', alignment: 'a4', n: 9, gauge: 1.435, side: 'L', switchLength: 6.1, switchAngle: null, station: 20 * K },
    { id: 't6', name: 'Far', alignment: 'a2', n: 9, gauge: 1.435, side: 'L', switchLength: 6.1, switchAngle: null, station: 900 * K },
  ] };
  p.h.reset(s);
  const sm = (v) => (v == null ? v : { sum: sumObj(v), json: JSON.stringify(v).length });
  const R = {};
  R.asm = s.alignments.map((a) => p.railAsm(a));
  R.plan = s.alignments.map((a) => { const r = p.railPlan(a); return r ? { curves: r.curves.length, segments: r.segments.length, stations: head(r.stations, 4), warnings: r.warnings.length, sum: sumObj(r.curves) + sumObj(r.segments), pivot: r.pivot } : null; });
  R.turnouts = s.alignments.map((a) => p.railTurnouts(a).map((t) => ({ ok: t.ok, id: t.id, name: t.name, n: t.n, side: t.side, show: t.show, problems: t.problems, toeSta: t.toeSta, endSta: t.endSta, speed: t.speed, lead: t.lead, rails: t.rails ? t.rails.map((r) => r.length) : null, sum: sm(t.centre), crossover: t.crossover ? sumObj(t.crossover) : null })));
  R.all = p.allTurnouts().map((x) => ({ alignment: x.alignment.id, n: x.placed.length }));
  R.site = S3.siteInput(p).turnouts.map((l) => ({ id: l.id, n: l.pts.length, sum: sumObj(l.pts), owner: l.owner }));
  out[units] = R;
}
console.log(JSON.stringify(out, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? '$' + (Number.isNaN(v) ? 'NaN' : v > 0 ? 'Inf' : '-Inf') : v)));
