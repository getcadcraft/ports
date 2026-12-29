// APP=<0.17.0 app folder> node --import ./loader.mjs s3_oracle.mjs > ../data/site3d_scene17_oracle.json   (APP defaults to ./app)
// site3d.js buildSite3D (0.17.0, the split builders: bodies, templates, hardscape, objects) on a hand-made input without grounds:
// corridor bodies (clipped and not), walls, a railway with turnouts, spots, PV tables, a pit, a terrain template, hardscape, plants,
// masses (one shaped), IFC references and a pipe network with structure types. The scene is compared as summaries of its arrays.
import { resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import { readFileSync } from 'node:fs';
const APP = resolve(process.env.APP || './app');
const imp = (f) => import(pathToFileURL(resolve(APP, f)).href);
const S = await imp('site3d.js'), R = await imp('site3d-rail.js'), T = await imp('tin.js'), I = await imp('i18n.js');
I.init({ strings: JSON.parse(readFileSync(resolve(APP, 'lang/en.json'), 'utf8')) });   // the words, so names and notes read as the app's English
const sum = (a) => { a = Array.from(a); let s = 0, w = 0; a.forEach((v, i) => { s += v; w += v * ((i % 13) + 1); }); return { n: a.length, sum: s, wsum: w, first: a.slice(0, 12), last: a.slice(-12) }; };
const opt = (a) => (a ? sum(a) : null);
const summary = (sc) => ({
  units: sc.units, origin: sc.origin, exag: sc.exag, notes: sc.notes, bbox: sc.bbox, roofs: sc.roofs,
  counts: { masses: 0, plants: 0, sleepers: 0, ...sc.counts },
  labels: sc.labels.map((l) => ({ text: l.text, at: l.at, kind: l.kind, pri: l.pri ?? null, color: l.color ?? null })),
  meshes: sc.meshes.map((m) => ({ key: m.key, name: m.name, onGround: !!m.onGround, positions: sum(m.positions), normals: sum(m.normals), colors: sum(m.colors), indices: sum(m.indices), owners: m.owners ?? null, triOwner: opt(m.triOwner) })),
  lines: sc.lines.map((l) => ({ key: l.key, name: l.name, color: l.color, positions: sum(l.positions), owners: l.owners ?? null, segOwner: opt(l.segOwner) })),
  instances: (sc.instances || []).map((s) => ({ key: s.key, shape: s.shape, name: s.name, count: s.count, at: sum(s.at), size: sum(s.size), rot: opt(s.rot), colors: sum(s.colors), owners: s.owners, instOwner: sum(s.instOwner) })),
  points: sc.points ? { ids: sc.points.ids, positions: sum(sc.points.positions) } : null,
});
// ---- corridors: five sections of a road along x, left and right sides, one with components
const det = (x, y0, sgn, z, layers) => [{ x, y: y0, z }, { x, y: y0 + sgn * 3.5, z: z - 0.05, code: 'EOP', layers }, { x, y: y0 + sgn * 5, z: z - 0.1, code: 'SH' }, { x, y: y0 + sgn * 9, z: z - 1.2, code: 'DL' }];
const comp = (key, kind, o0, z0, extra = {}) => ({ key, kind, poly: [{ o: o0, z: z0 }, { o: o0 + 1.5, z: z0 }, { o: o0 + 1.5, z: z0 - 0.4 }, { o: o0, z: z0 - 0.4 }], ...extra });
const secs = [];
for (let i = 0; i < 5; i++) {
  const x = 100 + i * 10, z = 50 + i * 0.3;
  const s = { sta: i * 10, det: { L: det(x, 300, 1, z, i < 3 ? [{ t: 0.1, course: 'surface' }, { t: 0.3, course: 'base' }] : undefined), R: det(x, 300, -1, z) } };
  if (i === 1 || i === 2) s.comps = { L: [comp('c1', 'curb', 3.5, z - 0.05), comp('c2', 'wall', 5, z - 0.1, { material: 'Gravel', tpl: 't1', name: 'Kerb' })], R: [] };
  secs.push(s);
}
const corridors = [
  { id: 'c1', name: 'Main', lines: { CL: [{ x: 100, y: 300, z: 50 }, { x: 140, y: 300, z: 51.2 }], EOP_L: [{ x: 100, y: 303.5, z: 49.95 }, { x: 140, y: 303.5, z: 51.1 }], DL_R: [{ x: 100, y: 291, z: 48.8 }, { x: 120, y: 291, z: 49.4 }, { x: 140, y: 291, z: 50 }] }, runs: false, sections: secs, clip: null, warnings: [{ text: 'No ground: flat stand-in' }], cornerFill: [{ fan: [[{ x: 110, y: 300, z: 50.3 }, { x: 114, y: 300, z: 50.4 }, { x: 112, y: 304, z: 50.35 }]] }] },
  { id: 'c2', name: 'Clipped', lines: { CL: [{ x: 100, y: 330, z: 50 }, { x: 140, y: 330, z: 51 }] }, runs: false, sections: secs.map((s) => ({ ...s, det: { L: s.det.L.map((q) => ({ ...q, y: q.y + 30 })), R: s.det.R.map((q) => ({ ...q, y: q.y + 30 })) }, comps: undefined })), clip: [[{ x: 90, y: 310 }, { x: 125, y: 310 }, { x: 125, y: 350 }, { x: 90, y: 350 }]], warnings: [], cornerFill: [] },
];
// ---- railway (as the rail oracle)
const mkSections = (n, nT) => { const out = []; let x = 200, y = 200; for (let i = 0; i < n; i++) { const cant = 0.02 * Math.sin(i / 2), tracks = []; for (let k = 0; k < nT; k++) { const c = k * 4.5; tracks.push({ c, slope: cant, rails: [{ o: c - 0.7175, z: 0.01 * i }, { o: c + 0.7175, z: 0.01 * i + cant }], sleeper: [{ z: 0.01 * i - 0.2 }, { z: 0.01 * i - 0.2 + cant }] }); } const L = [{ o: 0, z: -0.3 }, { o: 2.1, z: -0.3 }, { o: 3.5, z: -0.9, code: 'TOE' }]; out.push({ track: { p: { x, y }, r: { x: 0, y: 1 }, z0: 50 + i * 0.05, shape: { tracks, top: { L, R: L } } } }); x += 7.5; y += 0.5; } return out; };
const railItems = [{ kind: 'corridor', id: 'k1', name: 'Main line', rail: { units: 'm', rail: { rail: '60E1', sleeper: { material: 'concrete', length: 2.6, width: 0.25, depth: 0.2, spacing: 0.6 } } }, sections: mkSections(6, 2) }];
const tracks = R.railInput(railItems);
const turnouts = [{ pts: [{ x: 200, y: 200, z: 50 }, { x: 210, y: 201, z: 50.1 }, { x: 220, y: 203, z: 50.2 }], owner: { kind: 'alignment', id: 'a9', name: 'Siding' } }];
// ---- the rest
const table = (x, y, z, tilt) => ({ corners: [[x, y, z], [x + 4, y, z], [x + 4, y + 2, z + tilt], [x, y + 2, z + tilt]] });
const solar = [{ id: 'sa', name: 'Array', plan: { tables: [table(150, 250, 52, 0.5), table(156, 250, 52, 0.5)] } }];
const pits = [{ id: 'pit1', name: 'Pit', road: { pts: [[300, 300, 30], [310, 300, 28], [310, 310, 26]], width: 6 }, benches: [{ z: 30, loops: [[[300, 300], [320, 300], [320, 320], [300, 320]]] }] }];
let seed = 3; const rnd = () => (seed = (seed * 16807) % 2147483647) / 2147483647;
const gp = []; for (let i = 0; i <= 8; i++) for (let j = 0; j <= 8; j++) gp.push({ x: 400 + i * 10 + rnd() * 2, y: 400 + j * 10 + rnd() * 2, z: 20 + Math.sin(i / 2) });
const surf = T.buildSurface({ points: gp, breaklines: [] }).surface;
const rect = (x0, y0, x1, y1) => [{ x: x0, y: y0 }, { x: x1, y: y0 }, { x: x1, y: y1 }, { x: x0, y: y1 }];
const terrainTpl = [{ name: 'Topsoil', shape: rect(410, 410, 450, 450), holes: [], skip: null, surf, layers: [{ top: 0.15, bottom: 0, kind: 'topsoil' }, { top: 0, bottom: -0.3, material: 'Gravel' }], owner: { kind: 'terrain-template', id: 'tt1', name: 'Topsoil' } }];
const hard = [
  { kind: 'paving', owner: { kind: 'ls-hard', id: 'h1', name: 'Paving' }, top: [{ x: 0, y: 0, z: 100 }, { x: 10, y: 0, z: 100.1 }, { x: 10, y: 5, z: 100.2 }, { x: 0, y: 5, z: 100.1 }].map((p) => ({ ...p, x: p.x + 500, y: p.y + 500 })), th: 0.3 },
  { kind: 'kerb', owner: { kind: 'ls-hard', id: 'h7', name: 'Kerb' }, el: { at: { x: 520, y: 530, z: 100 }, body: { kind: 'prism', pts: [{ x: 0, y: 0 }, { x: 4, y: 0 }, { x: 4, y: 0.3 }, { x: 0, y: 0.3 }], z0: -0.2, z1: 0.15 } } },
];
const plants = [
  { x: 500, y: 520, z: 100, h: 6, s: 3, type: 'tree', form: 'palm', foliage: 'evergreen', owner: { kind: 'ls-plant', id: 'p1', name: 'Palm' }, seed: 'p1:0' },
  { x: 505, y: 520, h: 8, s: 4, type: 'tree', form: 'conifer', foliage: 'evergreen', owner: { kind: 'ls-plant', id: 'p2', name: 'Fir' }, seed: 'p2:1' },
  { x: 510, y: 520, z: 100, h: 0.6, s: 0.5, type: 'grass', form: 'tuft', foliage: 'grass', owner: { kind: 'ls-plant', id: 'p3', name: 'Grass' }, seed: 'p3:2' },
];
const walls = [{ owner: { kind: 'pad', id: 'pd1', name: 'Pad' }, walls: [{ pts: [{ x: 600, y: 600, ox: 600.5, oy: 600.5, top: 100.5, bottom: 99 }, { x: 610, y: 600, ox: 610.5, oy: 600.5, top: 101, bottom: 99.2 }, { x: 610, y: 605, ox: 610.5, oy: 605.5, top: 101.5, bottom: 99.5 }], closed: false }] }];
const spots = [{ kind: 'cut', dz: -1.234, extreme: true, x: 620, y: 620, zd: 98 }, { kind: 'fill', dz: 12.34, x: 625, y: 620, zd: 99 }, { kind: 'level', dz: 0, x: 630, y: 620, zd: 99 }];
const masses = [
  { id: 'm1', name: 'Block A', mass: { id: 'm1', name: 'Block A', pts: [{ x: 700, y: 700 }, { x: 720, y: 700 }, { x: 720, y: 715 }, { x: 700, y: 715 }], floors: 3, floorHeight: 3.2, base: 'mean', ground: 'eg', use: 'office', parcel: null }, z0: 40, zBottom: 38, levels: [], shape: null },
  { id: 'm2', name: 'Block B (shaped)', mass: { id: 'm2', name: 'Block B (shaped)', pts: [{ x: 740, y: 700 }, { x: 760, y: 700 }, { x: 760, y: 712 }], floors: 2, floorHeight: 3, base: 'mean', ground: 'eg', use: 'x', parcel: null }, z0: 41, zBottom: 41, levels: [], shape: { ref: [{ x: 0, y: 0 }, { x: 20, y: 0 }, { x: 20, y: 12 }], positions: [0, 0, 0, 20, 0, 0, 20, 12, 0, 10, 4, 8], indices: [0, 1, 2, 0, 1, 3, 1, 2, 3] } },
];
const ifcRefs = [{ positions: Float32Array.from([800, 800, 10, 810, 800, 10, 800, 810, 12, 810, 810, 12]), indices: Uint32Array.from([0, 1, 2, 1, 3, 2]) }];
const network = { name: 'Storm', type: 'storm', rules: {}, types: [{ id: 'u1', shape: 'rect', w: 36, l: 48, wall: 5 }, { id: 'u2', shape: 'round', dia: 60, wall: 6 }],
  structures: [{ id: 's1', name: 'MH1', x: 900, y: 900, rim: 20, sumpDepth: 1, dia: 48, type: 'u1' }, { id: 's2', name: 'MH2', x: 930, y: 910, rim: 19.5, sumpDepth: 1, dia: 48, type: 'u2' }, { id: 's3', name: 'MH3', x: 960, y: 920, dia: 48 }, { id: 's4', name: 'MH4', x: 990, y: 930, rim: 18, dia: 48 }],
  pipes: [{ id: 'p1', name: 'P1', from: 's1', to: 's2', dia: 18, invUp: 16, invDn: 15.5 }, { id: 'p2', name: 'P2', from: 's2', to: 's3', dia: 18, invUp: 15.4, invDn: 15 }, { id: 'p3', name: 'P3', from: 's3', to: 's4', dia: 18 }] };
const check = { problems: [{ id: 'p2' }, { id: 's4' }], structs: new Map([['s3', { rim: 18.5, sump: 15 }]]) };
const input = { units: 'ft', eg: null, fg: null, points: [{ n: '1', x: 90, y: 190, z: 10 }], interval: 1, major: 5, breaklines: [], alignments: [], corridors, pads: [], network, check, tracks, turnouts, walls, spots, solar, pits, terrainTpl, ifcRefs, masses,
  landscape: { hard, plants, unknown: 2 } };
const scenes = [];
for (const [name, opts] of [['default', { exag: 2 }], ['flat', { exag: 1, show: { cbodies: false, walls: false, track: false, solar: false, pit: false, masses: false, plants: false, hardscape: false, templates: false, spots: false, pipes: true } }], ['tplFalse', { exag: 3, show: { templates: 0, labels: false } }]]) {
  scenes.push({ name, opts, scene: summary(S.buildSite3D(input, opts)) });
}
const ser = (v) => JSON.parse(JSON.stringify(v, (k, x) => (x instanceof Map ? Object.fromEntries(x) : ArrayBuffer.isView(x) ? Array.from(x) : x)));
const raw = { X: Array.from(surf.X), Y: Array.from(surf.Y), Z: Array.from(surf.Z), tris: Array.from(surf.tris), ox: surf.ox, oy: surf.oy };
console.log(JSON.stringify({ railItems: ser(railItems), input: ser({ ...input, terrainTpl: terrainTpl.map((t) => ({ ...t, surf: undefined })) }), surf: raw, scenes }));
