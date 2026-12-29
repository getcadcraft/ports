// node --import ./loader.mjs lg_oracle.mjs   (APP = the 0.17.0 app folder; default ./app)
import { readFileSync } from 'node:fs';
const APP = process.env.APP || './app';
const I = await import(APP + '/i18n.js');
I.init({ strings: JSON.parse(readFileSync(APP + '/lang/en.json', 'utf8')) });
const T = await import(APP + '/tin.js');
const G = await import(APP + '/landscape/grade.js');
const dump = (sf) => ({ x: Array.from(sf.X), y: Array.from(sf.Y), z: Array.from(sf.Z), tris: Array.from(sf.tris), ox: sf.ox, oy: sf.oy });
const grid = (n, f, step = 10, x0 = 1000, y0 = 2000) => { const pts = []; for (let j = 0; j < n; j++) for (let i = 0; i < n; i++) pts.push({ x: x0 + i * step, y: y0 + j * step, z: f(i, j) }); return pts; };
const mkS = (pts) => T.buildSurface({ points: pts, breaklines: [] }).surface;
const surfs = {
  hill: mkS(grid(8, (i, j) => 100 + 0.3 * i + 0.1 * j + 2 * Math.sin(i / 2) * Math.cos(j / 3))),
  tilt: mkS(grid(7, (i, j) => 100 + 0.5 * i + 0.2 * j)),
  bowl: mkS(grid(9, (i, j) => 100 + 0.5 * Math.hypot(i - 4, j - 4) + ((i * 7 + j * 3) % 3) * 0.01 - (i === 4 && j === 4 ? 1.5 : 0) - (i === 6 && j === 2 ? 0.8 : 0))),
  flat: mkS(grid(5, () => 100)),
};
// long arrays are summarised (count, first, last, sum of every number in them) to keep the oracle small; the Rust test does the same
const dsum = (v) => (typeof v === 'number' ? (Number.isFinite(v) ? v : 0) : Array.isArray(v) ? v.reduce((a, x) => a + dsum(x), 0) : v && typeof v === 'object' ? Object.values(v).reduce((a, x) => a + dsum(x), 0) : 0);
const shrink = (v) => (Array.isArray(v) ? (v.length > 8 ? { _n: v.length, _first: shrink(v[0]), _last: shrink(v[v.length - 1]), _sum: dsum(v) } : v.map(shrink)) : v && typeof v === 'object' ? Object.fromEntries(Object.entries(v).map(([k, x]) => [k, shrink(x)])) : v);
const out = { clean: null, swale: [], area: [], items: [], slope: [], flow: [], pond: [], scene: [], S: {} };
for (const [k, s] of Object.entries(surfs)) out.S[k] = dump(s);
const raw = [
  null, 5, { kind: 'x', id: 'l1' }, { kind: 'swale', id: 'l1', pts: [{ x: 0, y: 0 }] },
  { kind: 'swale', id: 'l2', name: 'Sw\u0001ale', pts: [{ x: 1000, y: 2050 }, { x: 1100, y: 2050 }], depth: 0.5, bottom: 3, side: 4, fall: 2, link: { kind: 'x' } },
  { kind: 'swale', id: 'l3', pts: [{ x: 1000, y: 2050 }, { x: 'a', y: 1 }, { x: 1e10, y: 1 }, { x: 1100, y: 2050 }], depth: -1, bottom: 5000, side: 0, fall: 500 },
  { kind: 'platform', id: 'l4', pts: [{ x: 1020, y: 2020 }, { x: 1060, y: 2020 }, { x: 1060, y: 2060 }, { x: 1020, y: 2060 }], z: 101, fall: { pct: 2, dir: -90 }, cut: 2, fill: 4 },
  { kind: 'platform', id: 'l5', pts: [{ x: 0, y: 0 }, { x: 1, y: 0 }], z: 5 },
  { kind: 'platform', id: 'l6', pts: [{ x: 1020, y: 2020 }, { x: 1060, y: 2020 }, { x: 1060, y: 2060 }], z: 1e7, fall: { pct: 0, dir: 5 }, sides: [{ slope: 2 }] },
  { kind: 'berm', id: 'l7', name: '', pts: [{ x: 1030, y: 2030 }, { x: 1070, y: 2030 }, { x: 1070, y: 2070 }, { x: 1030, y: 2070 }], height: 2, cut: 3, fill: 3 },
  { kind: 'berm', id: 'x7', pts: [{ x: 0, y: 0 }, { x: 1, y: 0 }, { x: 1, y: 1 }] },
  { kind: 'area', id: 'l8', pts: [{ x: 1020, y: 2020 }, { x: 1080, y: 2020 }, { x: 1080, y: 2080 }, { x: 1020, y: 2080 }],
    spots: [{ id: 's1', x: 1050, y: 2050, z: 99 }, { id: 'bad', x: 1, y: 1, z: 1 }, { id: 's2', x: 1030, y: 2030, z: 98.5 }, { id: 's3', x: 5000, y: 2030, z: 98.5 }],
    contours: [{ id: 'c1', z: 99.5, pts: [{ x: 1030, y: 2040 }, { x: 1070, y: 2060 }] }, { id: 'c2', z: 99, pts: [{ x: 1030, y: 2040 }] }, { id: 'c3', z: 'a', pts: [{ x: 1, y: 1 }, { x: 2, y: 2 }] }] },
];
out.raw = raw;
const cleaned = { m: G.cleanGrading(raw, 'm'), ft: G.cleanGrading(raw, 'ft'), notArr: G.cleanGrading({}, 'ft') };
out.clean = cleaned;
const ls = { grading: cleaned.ft };
const lsM = { grading: cleaned.m };
for (const [sk, s] of Object.entries(surfs)) {
  for (const [lk, L, u] of [['ft', ls, 'ft'], ['m', lsM, 'm']]) {
    const items = G.gradeItems(L, u);
    out.items.push({ sk, lk, items: items.map((it) => ({ id: it.id, kind: it.kind, name: it.name, patch: shrink(it.patch(s)) })) });
  }
}
// extra swale cases
const sw = (pts, o = {}) => ({ id: 'l9', kind: 'swale', name: 'S', pts, depth: 1, bottom: 2, side: 3, fall: null, ...o });
const swales = {
  along: sw([{ x: 1010, y: 2050 }, { x: 1090, y: 2050 }]), bend: sw([{ x: 1010, y: 2020 }, { x: 1060, y: 2030 }, { x: 1060, y: 2080 }], { bottom: 0 }), steady: sw([{ x: 1010, y: 2050 }, { x: 1090, y: 2050 }], { fall: 3 }),
  start_off: sw([{ x: 5000, y: 2050 }, { x: 1090, y: 2050 }]), runs_off: sw([{ x: 1010, y: 2050 }, { x: 1300, y: 2050 }]), short: sw([{ x: 1010, y: 2050 }, { x: 1010, y: 2050 }]), wide: sw([{ x: 1010, y: 2050 }, { x: 1090, y: 2060 }], { bottom: 8, side: 2, depth: 2 }),
};
for (const [sk, s] of Object.entries(surfs)) for (const [k, w] of Object.entries(swales)) for (const u of ['ft', 'm']) out.swale.push({ sk, k, u, sw: w, r: shrink(G.swalePatch(s, w, u)) });
out.swaleSet = swales;
for (const [sk, s] of Object.entries(surfs)) out.area.push({ sk, r: G.gradeItems({ grading: cleaned.ft.filter((g) => g.kind === 'area') }, 'ft').map((it) => it.patch(s)).map(shrink) });
for (const [sk, s] of Object.entries(surfs)) {
  for (const lim of [undefined, [0.05, 1 / 3], [0.02], [0.01, 0.05, 0.1, 0.5]]) { const r = G.slopeClasses(s, lim); out.slope.push({ sk, lim: lim ?? null, r: shrink(r) }); }
  for (const [sp, o] of [[10, {}], [5, {}], [3, { max: 30 }], [0, {}], [7, { minSlope: 0.3 }]]) out.flow.push({ sk, sp, o, r: shrink(G.flowArrows(s, sp, o)) });
  for (const tol of [undefined, 1e-3, 0.5]) { const r = G.ponding(s, tol === undefined ? {} : { tol }); out.pond.push({ sk, tol: tol ?? null, ponds: shrink(r.ponds), fill: shrink( Array.from(r.fill).map((v) => (Number.isFinite(v) ? v : String(v)))) }); }
  for (const [u, o] of [['ft', {}], ['ft', { slope: { limits: [0.05, 0.2] } }], ['m', { flow: true, unitPerMm: 2.5 }], ['ft', { slope: { limits: [0.02] }, flow: true, unitPerMm: 1 }]]) out.scene.push({ sk, u, o, r: shrink(G.gradeSceneItems(ls, s, u, o)) });
}
out.scene.push({ sk: 'none', u: 'ft', o: { flow: true, slope: { limits: [0.1] } }, r: shrink(G.gradeSceneItems(ls, null, 'ft', { flow: true, slope: { limits: [0.1] } })) });
out.scene.push({ sk: 'nols', u: 'ft', o: {}, r: shrink(G.gradeSceneItems(null, surfs.hill, 'ft', {})) });
const text = JSON.stringify(out);
console.log(text);
