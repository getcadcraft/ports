// APP=<0.17.0 app folder> node --import ../oracle_js_w4_v4/loader.mjs ga_oracle.mjs > ../data/geo_agent_oracle.json   (APP defaults to ./app; run from tests/oracle_js_w5_v3)
// geo-agent.js geoTools(app): the sixteen definitions and a scripted session in m and ft on a Project holding every kind of geo item (made with cleanGeo):
// every read tool run, with its refusals (code, text, next). The project's ground is a surface of points; the alignment is a curved road.
import { resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import { readFileSync } from 'node:fs';
const APP = resolve(process.env.APP || './app');
const imp = (f) => import(pathToFileURL(resolve(APP, f)).href);
const I = await imp('i18n.js'); I.init({ strings: JSON.parse(readFileSync(resolve(APP, 'lang/en.json'), 'utf8')) });
const PJ = await imp('project.js'), GA = await imp('geo-agent.js'), GS = await imp('geo-state.js');
const enc = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? '$' + (Number.isNaN(x) ? 'NaN' : x > 0 ? 'Inf' : '-Inf') : x === undefined ? null : x)));
const lay = (unit, from, to, o = {}) => ({ unit, from, to, gamma: 18, gammaSat: 19, c: 5, phi: 28, ...o });
const raw = {
  borings: [
    { id: 'b1', name: 'B1', x: 10, y: 10, z: 100, depth: 12, water: 3, layers: [lay('Fill', 0, 2), lay('Clay', 2, 7, { cc: 0.3, cs: 0.05, e0: 0.9, sigmaC: 60, cv: 1e-7 }), lay('Sand', 7, 12, { phi: 34, es: 20000, nu: 0.3 })] },
    { id: 'b2', name: 'B2', x: 60, y: 20, z: 101, depth: 10, water: null, layers: [lay('Fill', 0, 3), lay('Clay', 3, 8, { cc: 0.25, cs: 0.04, e0: 0.8, sigmaC: 80, cv: 2e-7, cu: 40 }), lay('Rock', 8, 10)] },
    { id: 'b3', name: 'B3', x: 110, y: 30, z: 99, depth: 14, water: 5, layers: [lay('Fill', 0, 1.5), lay('Clay', 1.5, 6, { cc: 0.35, e0: 1, sigmaC: 40, cv: 1e-7 }), lay('Sand', 6, 14, { es: 25000, nu: 0.3 })] },
    { id: 'p1', name: 'P1', kind: 'probe', x: 35, y: 18, z: 100, depth: 6, layers: [lay('Fill', 0, 6)] },
  ],
  sections: [{ id: 'sec1', name: 'A-A', line: [{ x: 0, y: 5 }, { x: 70, y: 15 }, { x: 130, y: 30 }], width: 30 }, { id: 'sec2', line: [{ x: 0, y: 0 }, { x: 5, y: 0 }], width: 1 }],
  slopes: [{ id: 'sl1', name: 'Cut', section: 'sec1', method: 'bishop', ru: 0.1, materials: { Fill: { gamma: 18, c: 5, phi: 28 }, Clay: { gamma: 18, c: 8, phi: 20 }, Sand: { gamma: 19, c: 0, phi: 33 } }, surcharge: [{ x0: 10, x1: 30, q: 20 }] },
    { id: 'sl2', name: 'Ordinary', section: 'sec1', method: 'ordinary', kh: 0.1, water: 98, materials: { Fill: { gamma: 18, c: 5, phi: 28 }, Clay: { gamma: 18, c: 8, phi: 20 } } },
    { id: 'sl3', name: 'No section', section: 'none' }],
  settles: [{ id: 'se1', name: 'Footing', boring: 'b1', load: { q: 150, B: 3, L: 3, depth: 1 } }, { id: 'se2', boring: 'zz', load: { q: 100 } }, { id: 'se3', boring: 'p1', load: { q: 100 } }],
  junctions: [{ id: 'ju1', name: 'Cross', centre: { x: 500, y: 500 }, legs: [{ bearing: 0, halfWidth: 6 }, { bearing: 90, halfWidth: 6 }, { bearing: 180, halfWidth: 6 }, { bearing: 270, halfWidth: 8 }], radius: 9, speed: 50 }, { id: 'ju2', centre: { x: 0, y: 700 }, legs: [{ bearing: 0, halfWidth: 5 }, { bearing: 100, halfWidth: 5 }], curb: '3' }],
  stripes: [{ id: 'st1', name: 'Main', alignment: 'a1', plan: { lanesLeft: 1, lanesRight: 2, laneWidth: 3.6, centre: 'double', edge: true, breaks: [{ from: 20, to: 40 }] }, signs: [{ kind: 'stop', station: 30, side: 'R' }, { kind: 'speed', station: 80 }] }, { id: 'st2', name: 'Nowhere', alignment: 'zz', plan: {}, signs: [] }],
  nets: [{ id: 'nw1', name: 'Net', points: { A: { x: 0, y: 0, fixed: true }, B: { x: 100, y: 0, fixed: true }, C: { x: 52, y: 78 }, D: { x: 49, y: -60 } }, obs: [{ type: 'dist', from: 'A', to: 'C', value: 93.5, sd: 0.01 }, { type: 'dist', from: 'B', to: 'C', value: 94.1, sd: 0.01 }, { type: 'dist', from: 'A', to: 'D', value: 77.4, sd: 0.01 }, { type: 'dist', from: 'B', to: 'D', value: 78.2, sd: 0.01 }, { type: 'dist', from: 'C', to: 'D', value: 138.2, sd: 0.01 }, { type: 'dist', from: 'A', to: 'C', value: 99, sd: 0.01 }] }],
  pits: [{ id: 'pt1', name: 'Pit', nx: 10, ny: 9, nz: 6, size: [10, 10, 8], origin: [0, 0, 0], density: 2.6, price: 40, recovery: 0.9, processCost: 8, miningCost: 2, slope: 45, phases: 3, oreCapacity: 20000, moveCapacity: 60000, rampOn: 'yes', rampWidth: 6, samples: Array.from({ length: 14 }, (_, i) => ({ x: 20 + ((i * 37) % 60), y: 15 + ((i * 53) % 70), z: 10 + ((i * 29) % 40), grade: 0.5 + ((i * 7) % 11) / 4 })) },
    { id: 'pt2', name: 'Plain', nx: 6, ny: 6, nz: 4, size: [10, 10, 5], origin: [0, 0, 0], price: 30, recovery: 0.9, slope: 45, samples: Array.from({ length: 6 }, (_, i) => ({ x: 5 + i * 8, y: 10 + ((i * 17) % 40), z: 5 + i * 3, grade: 1 + i / 3 })) }],
  links: [{ id: 'lk1', name: 'Link', a: { x: 100, y: 100, h: 30 }, b: { x: 900, y: 500, h: 20 }, f: 6, clutter: 5, pt: 30, gt: 35, gr: 35, sensitivity: -85, towerWidth: 1.2, legCapacity: 400, legI: 5 }, { id: 'lk2', a: { x: 100, y: 100, h: 3 }, b: { x: 900, y: 500, h: 3 }, clutter: 15 }],
  covers: [{ id: 'cg1', name: 'Cover', tx: { x: 500, y: 300, h: 30 }, f: 2, pt: 30, gt: 10, sensitivity: -90, range: 400, step: 40, clutter: 3 }, { id: 'cg2', tx: { x: 500, y: 300, h: 30 }, range: 4000, step: 10 }],
  turnouts: [{ id: 'tu1', name: 'T8', n: 8, side: 'L' }, { id: 'tu2', name: 'Cross', n: 10, side: 'R', spacing: 4.5 }, { id: 'tu3', name: 'Bad', n: 8, switchLength: 40, switchAngle: 5 }],
  clearances: [{ id: 'cl1', name: 'Gauge', outline: [{ o: -1.6, z: 0.1 }, { o: 1.6, z: 0.1 }, { o: 1.6, z: 3.8 }, { o: 0, z: 4.6 }, { o: -1.6, z: 3.8 }], radius: 300, cant: 100, base: 1500, length: 20, bogie: 14 }],
  traverses: [{ id: 'tv1', name: 'Loop', start: { x: 0, y: 0 }, legs: [{ dist: 100, az: 0 }, { dist: 100, az: 90 }, { dist: 100, az: 180 }, { dist: 99.5, az: 270.1 }] }, { id: 'tv2', start: { x: 0, y: 0 }, end: { x: 100, y: 100 }, legs: [{ dist: 100, az: 0 }, { dist: 100, az: 90.3 }] }, { id: 'tv3', start: { x: 0, y: 0 }, legs: [{ dist: 100, az: 0 }, { dist: 100, az: 90 }, { dist: 100, az: 180 }, { dist: 100, az: 270 }] }],
};
const idf = (v, pre) => (v ? String(v) : pre + '0');
const out = { defs: null, geo: {}, sessions: {} };
for (const units of ['m', 'ft']) {
  const K = units === 'm' ? 1 : 3.28084;
  const p = new PJ.Project();
  p.state.units = units;
  p.state.alignments = [{ id: 'a1', name: 'Road', pis: [{ x: 0, y: 0, r: 0 }, { x: 100 * K, y: 0, r: 0 }, { x: 200 * K, y: 60 * K, r: 50 * K }, { x: 300 * K, y: 60 * K, r: 0 }], start: 0 }];
  const geo = GS.cleanGeo(JSON.parse(JSON.stringify(raw)), units, idf);
  p.state.geo = geo; out.geo[units] = enc(geo);
  const pts = []; let n = 1;
  for (let x = -20; x <= 1100; x += 25) for (let y = -20; y <= 700; y += 25) pts.push({ n: String(n++), x: x * K, y: y * K, z: (100 + 0.02 * x + 0.01 * y + 25 * Math.exp(-(((x - 500) / 150) ** 2 + ((y - 300) / 150) ** 2)) + 3 * Math.sin(x / 40)) * K, d: 'G' });
  p.setPoints(pts, 'ground');
  p.h.reset(p.state);
  let changed = 0;
  const app = { project: () => p, changed: () => { changed++; } };
  const tools = GA.geoTools(app);
  if (!out.defs) out.defs = enc(tools.map(({ run, ...d }) => d));
  const steps = [];
  const run = (name, args) => {
    const t = tools.find((x) => x.name === name);
    let r;
    try { r = { ok: true, r: enc(t.run(args)) }; } catch (e) { r = { ok: false, error: String(e.message), code: e.code ?? null, next: e.next ?? null, retry: e.retry ?? null, type: e.name }; }
    steps.push({ name, args, ...r, ...(name === 'geo_save' ? { geo: enc(p.state.geo?.[args.collection] ?? null), changed, seq: p.state.seq } : {}) });
  };
  run('geo_list', {}); run('geo_list', { collection: 'pits' }); run('geo_list', { collection: 'nets' }); run('geo_list', { collection: 'zz' });
  run('soil_profile', { section: 'sec1' }); run('soil_profile', { section: 'sec1', step: 20 * K }); run('soil_profile', { section: 'sec2' }); run('soil_profile', { section: 'nope' });
  run('slope_stability', { slope: 'sl1' }); run('slope_stability', { slope: 'sl2' }); run('slope_stability', { slope: 'sl1', circle: { xc: 60 * K, zc: 125 * K, R: 30 * K } }); run('slope_stability', { slope: 'sl3' }); run('slope_stability', { slope: 'nope' });
  run('settlement_run', { settle: 'se1' }); run('settlement_run', { settle: 'se2' }); run('settlement_run', { settle: 'se3' }); run('settlement_run', { settle: 'nope' });
  run('junction_run', { junction: 'ju1' }); run('junction_run', { junction: 'ju1', obstacles: [[{ x: 505 * K, y: 505 * K }, { x: 520 * K, y: 505 * K }, { x: 520 * K, y: 520 * K }, { x: 505 * K, y: 520 * K }]] }); run('junction_run', { junction: 'ju2' }); run('junction_run', { junction: 'nope' });
  run('stripe_run', { stripe: 'st1' }); run('stripe_run', { alignment: 'a1' }); run('stripe_run', { alignment: 'a1', plan: { lanesLeft: 2, centre: 'dashed' } });
  run('stripe_run', { polyline: [{ x: 0, y: 0 }, { x: 100 * K, y: 0 }, { x: 150 * K, y: 40 * K }] }); run('stripe_run', { stripe: 'st2' }); run('stripe_run', { alignment: 'zz' }); run('stripe_run', {});
  run('adjust_run', { net: 'nw1' }); run('adjust_run', { points: { A: { x: 0, y: 0, fixed: true }, B: { x: 100, y: 0, fixed: true }, C: { x: 50, y: 80 } }, obs: [{ type: 'dist', from: 'A', to: 'C', value: 94.3, sd: 0.01 }, { type: 'dist', from: 'B', to: 'C', value: 94.3, sd: 0.01 }, { type: 'az', from: 'A', to: 'C', value: 0.5, sd: 0.001 }] }); run('adjust_run', { points: {} }); run('adjust_run', { net: 'nope' });
  run('pit_run', { pit: 'pt1' }); run('pit_run', { pit: 'pt2' }); run('pit_run', { pit: 'nope' });
  run('link_run', { link: 'lk1' }); run('link_run', { link: 'lk2' }); run('link_run', { link: 'nope' });
  run('coverage_run', { cover: 'cg1' }); run('coverage_run', { cover: 'cg2' }); run('coverage_run', { cover: 'nope' });
  run('turnout_run', { turnout: 'tu1' }); run('turnout_run', { turnout: 'tu2' }); run('turnout_run', { turnout: 'tu3' }); run('turnout_run', { turnout: 'nope' });
  run('clearance_run', { clearance: 'cl1' }); run('clearance_run', { clearance: 'nope' });
  run('traverse_run', { traverse: 'tv1' }); run('traverse_run', { traverse: 'tv2' }); run('traverse_run', { traverse: 'tv3' }); run('traverse_run', { traverse: 'nope' });
  run('geo_drawing', {});
  run('geo_save', { collection: 'borings', item: { name: 'New', x: 5, y: 5, z: 100, depth: 8, layers: [lay('Fill', 0, 3), lay('Clay', 3, 8)] } });
  run('geo_save', { collection: 'borings', id: 'b2', item: { name: 'B2 again', x: 61, y: 21, z: 101, layers: [lay('Fill', 0, 4)] } });
  run('geo_save', { collection: 'borings', id: 'bnew', item: { x: 'x', y: 1 } });
  run('geo_save', { collection: 'sections', item: { name: 'B-B', line: [{ x: 0, y: 0 }, { x: 50, y: 'a' }] } });
  run('geo_save', { collection: 'sections', item: { name: 'B-B', line: [{ x: 0, y: 0 }, { x: 50, y: 5 }, { x: '60', y: 9 }], width: '12' } });
  run('geo_save', { collection: 'slopes', item: { name: 'S'.repeat(100), section: 'sec1', method: 'ordinary', ru: 3, materials: { A: { gamma: 100, c: -4, phi: 'x', cu: '5' } } } });
  run('geo_save', { collection: 'junctions', item: { centre: { x: 1, y: 2 }, legs: [{ bearing: 0 }, { bearing: 'q' }] } });
  run('geo_save', { collection: 'junctions', item: { centre: { x: 1, y: 2 }, legs: [{ bearing: 0, radius: 4 }, { bearing: 800, halfWidth: 0 }], crossings: 'ladder', curb: '3centre', show: 'no' } });
  run('geo_save', { collection: 'stripes', item: { alignment: 'a1', plan: { centre: 'dashed', edge: false, breaks: [{ from: 1, to: 2 }, { from: 'a' }] }, signs: [{ kind: 'stop', station: 5, side: 'L' }, { kind: 'bogus', station: 6 }] } });
  run('geo_save', { collection: 'links', item: { a: { x: 0, y: 0 }, b: { x: 100, y: 0, h: 9999 }, towerLegs: '3', terrain: 'nope' } });
  run('geo_save', { collection: 'links', item: { a: { x: 0, y: 0 } } });
  run('geo_save', { collection: 'covers', item: { tx: { x: 10, y: 10 }, range: 1, step: 99999 } });
  run('geo_save', { collection: 'pits', item: { size: [1, 'z'], origin: [1, 2], samples: [{ x: 1, y: 2, z: 3, grade: 4 }, { x: 1 }], nx: 500, rampOn: 'yes' } });
  run('geo_save', { collection: 'nets', item: { points: { A: { x: 1, y: 2, fixed: 1, sx: '0.5' }, B: { x: 'a', y: 2 } }, obs: [{ type: 'dist', from: 'A', to: 'B', value: '5', sd: 0.1, extra: 1, set: 3 }, { type: 'zz' }, { type: 'az', from: true }] } });
  run('geo_save', { collection: 'nets', item: { name: 'no points' } });
  run('geo_save', { collection: 'turnouts', item: { n: 99, side: 'R', switchAngle: 0, alignment: 'a1', station: 12.5 } });
  run('geo_save', { collection: 'clearances', item: { outline: [{ o: 0, z: 0 }, { o: 1, z: 1 }] } });
  run('geo_save', { collection: 'clearances', item: { outline: [{ o: 0, z: 0 }, { o: 1, z: 1 }, { o: 99, z: 99 }], curve: 'L', cant: 999 } });
  run('geo_save', { collection: 'traverses', item: { start: { x: 0, y: 0 }, legs: [{ dist: 5, az: 800 }], end: { x: 'a', y: 1 } } });
  run('geo_save', { collection: 'traverses', item: { start: { x: 0, y: 0 }, legs: [] } });
  run('geo_save', { collection: 'settles', item: { boring: 'b1', load: { q: -1, at: 'corner', method: '2:1' }, water: '' } });
  run('geo_save', { collection: 'plans', item: { show: 'no' } });
  run('geo_save', { collection: 'zz', item: { a: 1 } });
  run('geo_save', { collection: 'borings', item: 5 });
  run('geo_save', { collection: 'pits', id: 'pt1', item: { name: 'Replaced', samples: [] } });
  run('geo_list', {});
  out.sessions[units] = steps;
}
console.log(JSON.stringify(out));
