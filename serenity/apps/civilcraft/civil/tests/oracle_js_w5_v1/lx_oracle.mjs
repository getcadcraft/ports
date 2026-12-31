// APP=<0.17.0 app folder> node --import ../oracle_js_w4_v4/loader.mjs lx_oracle.mjs > ../../../io-civil/tests/data/landxml_of_oracle.json   (APP defaults to ./app)
// civil-agent.js landXmlOf on three projects: a TIN read from a file with marked breakline sides (<F b=…>), a railway with its cant block, a
// construction feature line that is not written and a pipe network; the same on points; and one with only alignments.
import { resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import { readFileSync } from 'node:fs';
const APP = resolve(process.env.APP || './app');
const imp = (f) => import(pathToFileURL(resolve(APP, f)).href);
const I = await imp('i18n.js'); I.init({ strings: JSON.parse(readFileSync(resolve(APP, 'lang/en.json'), 'utf8')) });
const PJ = await imp('project.js'), CA = await imp('civil-agent.js'), RL = await imp('rail.js');
const date = new Date(2026, 5, 15, 10, 20, 30);
const mk = (units) => {
  const p = new PJ.Project();
  const s = p.state; s.units = units; s.name = 'Test & <site>';
  const K = units === 'm' ? 1 : 3.28084;
  const rail = { ...RL.railDefaults(units), on: true };
  s.alignments = [
    { id: 'a1', name: 'Main line', pis: [{ x: 0, y: 0 }, { x: 300 * K, y: 0 }, { x: 500 * K, y: 100 * K, r: 400 * K, cant: 100 }, { x: 700 * K, y: 300 * K }], start: 0, pvis: [{ sta: 0, z: 100 }, { sta: 760 * K, z: 104 }], rail, design: { speed: units === 'm' ? 120 : 75, unit: units === 'm' ? 'km/h' : 'mph' } },
    { id: 'a2', name: 'Road', pis: [{ x: 0, y: 200 * K }, { x: 400 * K, y: 200 * K }], start: 0, pvis: [{ sta: 0, z: 100 }, { sta: 400 * K, z: 101 }] },
    { id: 'a3', name: 'Flat', pis: [{ x: 0, y: 400 * K }, { x: 300 * K, y: 400 * K }], start: 0, pvis: [] },
  ];
  s.features = [{ id: 'f1', name: 'Kerb', pts: [{ x: 10, y: 10, z: 100 }, { x: 60, y: 20, z: 101 }], closed: false }, { id: 'f2', name: 'Guide', pts: [{ x: 0, y: 0, z: 100 }, { x: 5, y: 5, z: 100 }], closed: false, construction: true }];
  s.network = { name: 'Net', type: 'storm', rules: {}, structures: [{ id: 's1', name: 'MH1', x: 30, y: 100, rim: 100, inv: 97, dia: 1.2 }, { id: 's2', name: 'MH2', x: 80, y: 100, rim: 100, inv: 96.5, dia: 1.2 }], pipes: [{ id: 'p1', name: 'P1', from: 's1', to: 's2', dia: 0.3, n: 0.013 }] };
  return p;
};
const out = {};
{
  const p = mk('m');
  const pts = [], faces = []; let nn = 0;
  for (let j = 0; j < 4; j++) for (let i = 0; i < 4; i++) pts.push({ x: 100 + i * 10, y: 50 + j * 10, z: 100 + i * 0.5 + j * 0.25 });
  for (let j = 0; j < 3; j++) for (let i = 0; i < 3; i++) { const a = j * 4 + i; faces.push([a, a + 1, a + 5], [a, a + 5, a + 4]); }
  p.state.surface.tin = { pts, faces, edges: [[0, 5], [5, 10], [3, 7], [2, 99], [1, 1.5]] };
  p.state.surface.name = 'Read TIN';
  p.h.reset(p.state);
  out.tin = CA.landXmlOf(p, { date });
}
{
  const p = mk('ft');
  const g = []; let nn = 1;
  for (let x = 0; x <= 40; x += 10) for (let y = 0; y <= 30; y += 10) g.push({ n: String(nn++), x, y, z: 100 + x * 0.01 + y * 0.02, d: 'G' });
  p.setPoints(g, 'ground');
  p.state.surface.name = '';
  p.h.reset(p.state);
  out.points = CA.landXmlOf(p, { date });
}
{
  const p = mk('m'); p.state.network = null; p.state.features = [];
  p.h.reset(p.state);
  out.alignments = CA.landXmlOf(p, { date });
}
console.log(JSON.stringify(out));
