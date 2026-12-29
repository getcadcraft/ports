// node --import ./loader.mjs xr_oracle.mjs   (APP = the 0.17.0 app folder; default ./app is a symlink in this folder)
import { readFileSync } from 'node:fs';
const APP = process.env.APP || './app';
const I = await import(APP + '/i18n.js');
I.init({ strings: JSON.parse(readFileSync(APP + '/lang/en.json', 'utf8')) });
const { Project } = await import(APP + '/project.js');
const X = await import(APP + '/xref.js');
const RB = await import(APP + '/ref-bundle.js');
const NOW = '2026-12-03T10:00:00.000Z', NOW2 = '2026-12-04T11:30:00.000Z';
const ground = (p, z) => { const pts = []; let n = 1; for (let x = 0; x <= 100; x += 50) for (let y = 0; y <= 100; y += 50) pts.push({ n: String(n++), x, y, z: z + (x === 50 && y === 50 ? 2 : 0), d: 'G' }); p.setPoints(pts, 'ground'); };
const al = (id, name, y, z) => ({ id, name, start: 0, pis: [{ x: 0, y, r: 0 }, { x: 100, y, r: 0 }], pvis: [{ sta: 0, z, L: 0 }, { sta: 100, z, L: 0 }] });
const source = (z, name, aligns, units) => { const p = new Project(); if (units) p.change('u', (s) => { s.units = units; }); p.change('n', (s) => { s.name = name; }); ground(p, z); p.change('al', (s) => { s.alignments = aligns; }); return p; };
const out = { steps: [], sig: [] };
const rec = (name, v, mine) => out.steps.push({ name, v, undo: mine ? mine.undoStack.length : null, refs: mine ? X.refsOf(mine) : null, gsig: mine ? RB.groundSig(mine) : null, ids: mine ? { al: mine.state.alignments.map((a) => [a.id, a.name, a.ref?.file ?? null, a.ref?.corridor ?? null]), sf: mine.extraList().map((m) => [m.id, m.name, m.ref?.file ?? null, m.ref?.role ?? null, m.nPts, m.nTris]), seq: mine.state.seq } : null });
// tinSig on fixed inputs
const P = (a) => a.map(([x, y, z]) => ({ x, y, z }));
out.sig = [X.tinSig([], []), X.tinSig(P([[0, 0, 0], [1, 0, 0.5], [0, 1, 1e-7]]), [[0, 1, 2]]), X.tinSig(P([[1234567.891, -98765.4321, 1e9], [0.1234567, 7e12, -3.5]]), [[0, 1, 0], [1, 1, 1]]), X.tinSig(P([[NaN, 1, 2]]), []), X.tinSig(P([[1e15, 1e-9, -1e15]]), [[4294967295, 4294967296, 2147483648]])];
const s1 = source(90, 'Alpha', [al('a1', 'Road', 0, 100), al('a2', 'Side', 50, 101)]);
const s2 = source(95, 'Beta', [al('a1', 'Road', 0, 100), al('a2', 'Spur', 25, 103)]);
s2.addExtraSurfaces('x', [{ name: 'Pond', pts: P([[10, 10, 80], [40, 10, 81], [10, 40, 82], [40, 40, 83]]), faces: [[0, 1, 2], [1, 3, 2]] }]);
s2.change('pad', (s) => { s.pads = [{ id: 'pd1', name: 'Pad', z: 99, pts: [{ x: 20, y: 20 }, { x: 60, y: 20 }, { x: 60, y: 60 }, { x: 20, y: 60 }] }]; });
const sm = source(10, 'Metric', [al('a1', 'Road', 0, 12)], 'm');
out.list = { s1: X.listSource(s1), s2: X.listSource(s2), sm: X.listSource(sm) };
out.surf = { s1: X.surfacesOf(s1).map((g) => ({ name: g.name, kind: g.kind, role: g.role, n: g.pts.length, f: g.faces.length, sig: X.tinSig(g.pts, g.faces) })), s2: X.surfacesOf(s2).map((g) => ({ name: g.name, kind: g.kind, role: g.role, n: g.pts.length, f: g.faces.length, sig: X.tinSig(g.pts, g.faces) })) };
const mine = new Project();
rec('empty-container', X.containerInfo(mine), mine);
rec('ref-alpha', X.referenceFile(mine, s1, 'alpha.cc', { surfaces: '*', alignments: '*', now: NOW }), mine);
rec('again', X.referenceFile(mine, s1, 'alpha.cc', { surfaces: '*', alignments: '*', now: NOW }), mine);
rec('nofile', X.referenceFile(mine, s1, '', { surfaces: '*', now: NOW }), mine);
rec('nothing', X.referenceFile(mine, s2, 'beta.cc', { surfaces: [], alignments: [], now: NOW }), mine);
rec('units', X.referenceFile(mine, sm, 'metric.cc', { surfaces: '*', alignments: '*', now: NOW }), mine);
rec('ref-beta-some', X.referenceFile(mine, s2, 'beta.cc', { surfaces: ['Pond', 'Nope'], alignments: ['a2'], corridor: true, now: NOW }), mine);
rec('ref-beta-more', X.referenceFile(mine, s2, 'beta.cc', { surfaces: '*', alignments: '*', now: NOW }), mine);
rec('container', X.containerInfo(mine), mine);
rec('check-same', X.checkSources(mine, new Map([['alpha.cc', s1], ['beta.cc', s2]])), mine);
rec('check-nofile', X.checkSources(mine, { 'alpha.cc': s1 }), mine);
// the blocked edit
mine.change('hack', (s) => { s.alignments[0].pis = []; });
rec('blocked', { blocked: mine.refBlocked }, mine);
mine.change('rename', (s) => { s.alignments[0].name = 'Renamed'; });
rec('after-rename', { blocked: mine.refBlocked }, mine);
// the sources change
s1.change('al2', (s) => { s.alignments[0].pis = [{ x: 0, y: 0, r: 0 }, { x: 120, y: 5, r: 0 }]; });
ground(s1, 91);
s2.change('drop', (s) => { s.alignments = s.alignments.filter((a) => a.id === 'a1'); });
rec('check-changed', X.checkSources(mine, new Map([['alpha.cc', s1], ['beta.cc', s2]])), mine);
rec('refresh-alpha', X.refreshFile(mine, s1, 'alpha.cc', { now: NOW2 }), mine);
rec('refresh-beta', X.refreshFile(mine, s2, 'beta.cc', { now: NOW2 }), mine);
rec('refresh-none', X.refreshFile(mine, s2, 'none.cc', { now: NOW2 }), mine);
rec('check-after', X.checkSources(mine, new Map([['alpha.cc', s1], ['beta.cc', s2]])), mine);
rec('unref-beta', X.unreference(mine, 'beta.cc'), mine);
rec('unref-none', X.unreference(mine, 'beta.cc'), mine);
mine.change('own', (s) => { s.pads = [{ id: 'pd9', name: 'Own', z: 90, pts: [{ x: 0, y: 0 }, { x: 5, y: 0 }, { x: 5, y: 5 }] }]; });
rec('container-own', X.containerInfo(mine), mine);
// units adopted by an empty file
const m2 = new Project();
rec('adopt', X.referenceFile(m2, sm, 'metric.cc', { surfaces: '*', alignments: '*', adoptUnits: true, now: NOW }), m2);
out.adoptUnits = m2.state.units;
console.log(JSON.stringify(out));
