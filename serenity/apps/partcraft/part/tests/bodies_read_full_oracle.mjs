// Node oracle for bodies.js readBodies (0.17.0) with the readers it uses (readFrame, readLine, readCurveItem, pointRef, pathItem).
// part.js does not export readDir, so its source is cut out as it is, like tests/bodies_read17_oracle.mjs does.
//   for s in 0 1 2 3 4 5 6 7; do node tests/bodies_read_full_oracle.mjs /path/to/partcraft-0.17.0/app $s > tests/data/bodies_read_full_${s}_oracle.json; done
// (the cases are dealt out to eight files so that none is large: case n goes to file n % 8)
import { pathToFileURL } from 'node:url';
import { readFileSync } from 'node:fs';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const url = (f) => pathToFileURL(path.join(appDir, f)).href;
const I18N = await import(url('i18n.js'));
I18N.init({ locale: 'en', strings: JSON.parse(readFileSync(path.join(appDir, 'lang/en.json'), 'utf8')) });
const B = await import(url('bodies.js'));
const D = await import(url('design-features.js'));
const P = await import(url('part.js'));
const PJ = await import(url('path-joined.js'));
const t = I18N.t;
const src = readFileSync(path.join(appDir, 'part.js'), 'utf8');
const cut = (start) => { const i = src.indexOf(start); const j = src.indexOf('\n}\n', i); return src.slice(i, j + 3); };
const numL = src.split('\n').find((l) => l.startsWith('const num = '));
const vecL = src.split('\n').find((l) => l.startsWith('const vec3 = '));
const readDir = new Function('t', `${numL}\n${vecL}\n${cut('function readDir')}\nreturn readDir;`)(t);
const ids = new Set(['f1', 'f2', 'f3', 'f4', 'f5', 'f6', 'f7']);
const types = new Map([['f1', 'sketch'], ['f2', 'extrude'], ['f3', 'sketch'], ['f4', 'point'], ['f5', 'plane'], ['f6', 'axis'], ['f7', 'sketch3d']]);
const NAME_RE = /^f\d{1,16}\.[a-z]+(:[A-Za-z0-9_:-]{1,40})?([@~]f\d{1,16}(#(\d{1,4}|m))?){0,24}$/;
const goodName = (n) => typeof n === 'string' && n.length <= 400 && NAME_RE.test(n);
const nameFeatures = (name) => {
  const set = new Set();
  const m = /^(f\d+)\./.exec(name || '');
  if (m) set.add(m[1]);
  for (const k of String(name || '').matchAll(/[@~](f\d+)/g)) set.add(k[1]);
  return [...set];
};
const c = { ids, types, goodName, nameFeatures, readPlane: P.readPlane, readDir };
const R = D.makeReaders(c);
const jsonable = (x) => JSON.parse(JSON.stringify(x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v)));
const cases = [];
const run = (f, name = 'F') => { const g = { name }; try { const h = B.readBodies(f, g, c, R); return { ok: { handled: h, g: jsonable(g) } }; } catch (e) { return { err: e.message, g: jsonable(g) }; } };
const C = (op, f, name = 'F') => cases.push({ op, args: { f: jsonable(f), name }, out: run(f, name) });
const N = '$undefined';
const edge = { faces: ['f2.top', 'f2.left'], at: [1, 2, 3] };
const face = { name: 'f2.top', at: [0, 0, 1] };
const pt = { kind: 'fixed', p: [1, 2, 3] };
const bodies = ['f2', 'f2:1', 'f2@f3#1', 'f2:3@f3#2@f3#4'];
const dir = { kind: 'world', axis: 'x' };
const plane = { kind: 'base', name: 'top' };
const pick = { sketch: 's', line: 'l1' };
const pick2 = { body: 'f2', edge: { faces: ['f2.top', 'f2.left'], at: [1, 2, 3] } };
const bases = {
  combine: { type: 'combine', op: 'cut', target: 'f2', tools: ['f2:1'], keep: false, gap: 0.5, sides: { axis: 'z' }, opts: { tol: 0.1, merge: 'flat', each: true }, shared: 'surface', keepRemoved: true, keepTarget: true, targets: ['f2:1', 'f2@f3#1'] },
  slidepocket: { type: 'slidepocket', target: 'f2', tools: ['f2:1'], dir, flip: true, gap: 0.2, back: 'fitted' },
  movebody: { type: 'movebody', bodies: ['f2'], mode: 'frames', dx: 1, dy: 2, dz: 3, from: pt, to: pt, axis: dir, edge, face, angle: 45, planes: [plane, { kind: 'ref', feature: 'f5' }], flip: true, copy: true,
    fromFrame: { kind: 'corner', x: edge, y: edge }, toFrame: { kind: 'face', face, edge, end: 1 }, ox: 1, oy: 2, oz: 3, rx: 10, ry: 20, rz: 30, offset: [1, 2, 3], slide: true, byPoints: true, gap: 1, align: 'line', lines: [{ kind: 'edge', edge }, null] },
  scalebody: { type: 'scalebody', bodies: ['f2'], uniform: false, s: 2, sx: 1, sy: 2, sz: 3, point: pt, match: { a: { edge }, b: { faces: [face, face] }, along: true }, fixed: face },
  split: { type: 'split', body: 'f2', tool: plane, keep: 'positive', pieces: 3, connector: 'peg', connD: 5, connL: 6, clearance: 0.2, perFace: 2, wall: 2, offset: 1.5, depth: 2 },
  offsetbody: { type: 'offsetbody', bodies: ['f2'], d: 0.5, sides: { ref: { kind: 'face', face } } },
  removebody: { type: 'removebody', bodies: ['f2', 'f2:1'] },
  separate: { type: 'separate', bodies: ['f2'] },
  web: { type: 'web', sketch: 'f1', t: 3, side: 'mid', join: false, draft: 5, draftAt: 'root' },
  cells: { type: 'cells', body: 'f2', planes: [plane, plane] },
  boundaryfill: { type: 'boundaryfill', bodies: ['f2'], planes: [plane], keep: [{ n: 1, at: [1, 2, 3] }, { n: 2, at: [0, 0, 0] }], surfaces: [{ surface: 's1', key: 'abc', name: 'Skin' }, { surface: 's2' }] },
  panels: { type: 'panels', body: 'f2', t: 18, keepInside: true, steps: [{ n: 1, dir: [1, 0, 0], d: 5, t: null, setback: 0, skip: false }] },
  weld: { type: 'weld', bodies: ['f2'], off: ['a'], leg: 4, width: 6, height: 2, tacks: false, tackLength: 10, pitch: 40, gap: 0.5, order: ['a'], process: 'tig', surface: false, passes: 3 },
  envelope: { type: 'envelope', bodies: ['f2'], shape: 'box', axis: 'z', margin: 2, sides: [1, 2, 3, 4, 5, 6] },
  pathpattern: { type: 'pathpattern', seeds: ['f1', 'f2'], bodies: ['f2'], path: [{ sketch: 'f1', entities: ['e1'] }, { edge }, { curve: 'c1', key: 'k', name: 'n' }, { sketch: 'f7' }], count: 4, spacing: 'chord', d: 20, orient: 'fixed', reverse: true },
  lpattern: { type: 'lpattern', bodies: ['f2'] },
  cpattern: { type: 'cpattern', bodies: [] },
};
const weldBase = { type: 'weld', bodies: [], off: [], leg: 4, width: 6, height: 2, tacks: false, tackLength: 10, pitch: 40, gap: 0.5 };
const welds = {
  stitch: { stitch: true, stitchLength: 50, stitchPitch: 150, stitchSides: 'chain' },
  spots: { spots: true, spotDiameter: 6, spotInset: 10, spotBy: 'pitch', spotPitch: 40, spotCount: 5 },
  seam: { seam: true, seamWidth: 5, seamInset: 10, seamShow: 'nugget', seamInto: 40 },
  flare: { flare: true, flareFill: 6 },
  projections: { projections: true, projSketch: 's', projShape: 'round', projDiameter: 5, projRing: 1.5, projLength: 8, projWidth: 4, projTurn: 0, projInto: 40 },
  plug: { plug: true, studSketch: 's', studDiameter: 6, studLength: 20, plugDepth: 3 },
  along: { along: [{ sketch: 's', entities: ['a', 'b'] }, { sketch: 't' }], alongShape: 'round', alongD: 6, alongTurn: 0 },
  picked: { picked: true, picks: [pick, pick2] },
};
const junk = [undefined, null, 0, 1, -1, 2, 5, 1.5, 11, 101, 1e7, -1e7, 1e9, 'x', '', 'cut', 'pitch', [], [1, 2, 3], {}, true, false, 'f2', ['f2'], ['f9'], 'positive'];
const un = (v) => (v === undefined ? N : v);
// the plain cases
for (const [k, b] of Object.entries(bases)) C(`ok:${k}`, b);
for (const [k, w] of Object.entries(welds)) C(`ok:weld-${k}`, { ...weldBase, ...w });
C('ok:weld-minimal', weldBase);
// leave one field out, or put each junk value in its place
const mutate = (name, b) => {
  for (const key of Object.keys(b)) {
    if (key === 'type') continue;
    const f0 = { ...b }; delete f0[key]; C(`del:${name}.${key}`, f0);
    for (const j of junk) { if (j === undefined) continue; C(`set:${name}.${key}`, { ...b, [key]: j }); }
  }
};
for (const [k, b] of Object.entries(bases)) mutate(k, b);
for (const [k, w] of Object.entries(welds)) { mutate(`weld-${k}`, { ...weldBase, ...w }); }
mutate('weld-base', weldBase);
// the nested pieces
const sub = (name, base, key, values) => values.forEach((v) => C(`sub:${name}`, { ...base, [key]: v }));
sub('sides', bases.offsetbody, 'sides', [{ axis: 'x' }, { axis: 'q' }, { axis: 'x', ref: dir }, { ref: dir }, { ref: { kind: 'edge', edge } }, { ref: { kind: 'edge', edge: {} } }, { ref: { kind: 'face', face: {} } }, { ref: { kind: 'ref', feature: 'f5' } }, { ref: { kind: 'ref', feature: 'f1' } }, { ref: { kind: 'fixed', o: [0, 0, 0], d: [0, 0, 1] } }, { ref: 5 }, { ref: [] }, { ref: {} }, [], 'x', { }, { a: 1 }]);
sub('opts', bases.combine, 'opts', [{}, { tol: 0 }, { tol: -1 }, { tol: 1e-10 }, { tol: 1000 }, { tol: 1001 }, { merge: true }, { merge: false }, { merge: 'all' }, { merge: 'x' }, { each: false }, { each: 1 }, { zip: 1 }, { tol: 5, merge: 'flat', each: true }, [], 5]);
sub('gap', bases.combine, 'gap', [0, 0.5, 10, 10.5, -1, null, 'x']);
sub('sides-no-gap', { ...bases.combine, gap: undefined, op: 'join' }, 'sides', [{ axis: 'x' }]);
sub('frames', bases.movebody, 'fromFrame', [{ kind: 'corner', x: edge, y: edge }, { kind: 'corner', x: edge }, { kind: 'face', face, edge }, { kind: 'face', face, edge, end: 0 }, { kind: 'face', face, edge, end: 2 }, { kind: 'points', origin: pt, x: pt, xy: pt }, { kind: 'points', origin: pt }, { kind: 'x' }, {}, 5, [], { kind: 'points', origin: { kind: 'center', edge }, x: { kind: 'mark', mark: 'mid', p: [1, 2, 3], edge }, xy: { kind: 'mark', mark: 'body', p: [1, 2, 3], bodies: ['f2'] } }]);
sub('lines', bases.movebody, 'lines', [[], [null], [dir], [{ kind: 'edge', edge }], [{ kind: 'round', face }], [{ kind: 'round' }], [5], [dir, dir, dir], 'x', [{ kind: 'zzz' }], [[]]]);
sub('from', bases.movebody, 'from', [{ kind: 'center', edge }, { kind: 'center' }, { kind: 'mark', mark: 'corner', p: [0, 0, 0], edge }, { kind: 'mark', mark: 'face', p: [0, 0, 0], face }, { kind: 'mark', mark: 'face', p: [0, 0, 0] }, { kind: 'mark', mark: 'onface', p: [0, 0, 0], face }, { kind: 'mark', mark: 'onaxis', p: [0, 0, 0], face }, { kind: 'mark', mark: 'onaxis', p: [0, 0, 0], edge }, { kind: 'mark', mark: 'onaxis', p: [0, 0, 0] }, { kind: 'mark', mark: 'body', p: [0, 0, 0], bodies: ['f2', 'f2:1@f3#2'] }, { kind: 'mark', mark: 'body', p: [0, 0, 0], bodies: [] }, { kind: 'mark', mark: 'body', p: [0, 0, 0], bodies: ['f9'] }, { kind: 'mark', mark: 'body', p: [0, 0, 0], bodies: ['x'] }, { kind: 'mark', mark: 'pen', p: [0, 0, 0] }, { kind: 'mark', mark: 'mid', p: [0, 0] }, { kind: 'vertex', edge, p: [1, 2, 3] }, { kind: 'sketch', sketch: 'f1', entity: 'e1' }, { kind: 'sketch', sketch: 'f2', entity: 'e1' }, { kind: 'ref', feature: 'f4' }, { kind: 'ref', feature: 'f1' }]);
sub('match', bases.scalebody, 'match', [{}, { a: null, b: null }, { a: { edge }, b: { face } }, { a: { faces: [face] } }, { a: { faces: [face, face] }, b: { edge: 5 } }, { a: 5 }, { a: {} }, { a: [] }, { along: 1 }, [], 5, { a: { edge: null } }]);
sub('path', bases.pathpattern, 'path', [[], [{ curve: 'c' }], [{ curve: '' }], [{ curve: 'c', key: '' }], [{ curve: 'c', key: 'k'.repeat(41) }], [{ curve: 'c', name: 5 }], [{ curve: 'c', name: 'n'.repeat(201) }], [{ curve: 'c'.repeat(65) }], [{ curve: 'c', extra: 1 }], [{ sketch: 'f3' }], [{ sketch: 'f2' }], [{ sketch: 'f1', entities: 'x' }], [{ sketch: 'f1', entities: null }], [{ sketch: 'f1', entities: ['a b'] }], [{ edge }], [{ edge: {} }], [{}], [null], [5], 'x', Array.from({ length: 201 }, () => ({ curve: 'c' })), Array.from({ length: 200 }, () => ({ curve: 'c' }))]);
sub('planes', bases.cells, 'planes', [[], Array.from({ length: 10 }, () => plane), Array.from({ length: 11 }, () => plane), [{ kind: 'x' }], [{ kind: 'ref', feature: 'f5' }], [{ kind: 'ref', feature: 'f2' }], [{ kind: 'fixed', o: [0, 0, 0], n: [0, 0, 1] }], [{ kind: 'fixed', o: [0, 0, 0], n: [0, 0, 0] }], 'x']);
sub('tool', bases.split, 'tool', [{ kind: 'sketch', sketch: 'f1' }, { kind: 'sketch', sketch: 'f2' }, { kind: 'sketch' }, plane, { kind: 'x' }, null, 5, undefined]);
sub('keep', bases.boundaryfill, 'keep', [[], [{ n: 1, at: [0, 0, 0] }, { n: 1, at: [0, 0, 0] }], [{ n: 0, at: [0, 0, 0] }], [{ n: 9999, at: [0, 0, 1e7] }], [{ n: 9999, at: [0, 0, 1e7 + 1] }], [{ n: 1.5, at: [0, 0, 0] }], [null], [{ n: 1 }], [{ n: 1, at: [0, 0] }], Array.from({ length: 100 }, (_, i) => ({ n: i + 1, at: [0, 0, 0] })), Array.from({ length: 101 }, (_, i) => ({ n: i + 1, at: [0, 0, 0] }))]);
sub('surfaces', bases.boundaryfill, 'surfaces', [[], [{ surface: 's1' }, { surface: 's1' }], [{ surface: '' }], [null], 'x', Array.from({ length: 30 }, (_, i) => ({ surface: `s${i}` })), Array.from({ length: 31 }, (_, i) => ({ surface: `s${i}` }))]);
sub('bodylist', bases.removebody, 'bodies', [[], bodies, ['f2:1@f3#'], ['f2@f3#1@f3#2'], ['F2'], ['f9'], ['f2@f9#1'], [5], ['f' + '1'.repeat(17)], Array.from({ length: 500 }, () => 'f2'), Array.from({ length: 501 }, () => 'f2'), 'x', null, {}, ['f2:12345'], ['f2:1234']]);
sub('picks', { ...weldBase, ...welds.picked }, 'picks', [[], [pick], [{ sketch: 's'.repeat(64), line: 'l' }], [{ sketch: 's'.repeat(65), line: 'l' }], [{ sketch: 's' }], [{ body: 'f2', edge: { faces: ['a', 'b'], at: [1, 2, 3], lines: [1, 2] } }], [{ body: 'f2', edge: { faces: ['a'], at: [1, 2, 3] } }], [{ body: 'f2', edge: { faces: ['a', 'b'], at: [1, 2, 'x'] } }], [{ body: 'f2', edge: { faces: ['a', 'b'], at: [1, 2, 3], lines: Array.from({ length: 9 }, () => 1) } }], [null], [5], Array.from({ length: 200 }, () => pick), Array.from({ length: 201 }, () => pick)]);
sub('along', { ...weldBase, ...welds.along }, 'along', [[], [{ sketch: 's', entities: [] }], [{ sketch: 's', entities: 'x' }], [{ sketch: 's', entities: [5] }], [{ sketch: 5 }], [null], [{ sketch: 's', entities: null }], Array.from({ length: 200 }, () => ({ sketch: 's' })), Array.from({ length: 201 }, () => ({ sketch: 's' })), 'x']);
// combinations that clash
for (const [a, b] of [['stitch', 'spots'], ['stitch', 'seam'], ['spots', 'seam'], ['spots', 'flare'], ['flare', 'seam'], ['projections', 'flare'], ['projections', 'stitch'], ['plug', 'picked'], ['plug', 'along'], ['along', 'picked'], ['along', 'spots'], ['picked', 'seam'], ['plug', 'stitch'], ['plug', 'projections']]) C(`clash:${a}+${b}`, { ...weldBase, ...welds[a], ...welds[b] });
for (const k of ['stitch', 'spots', 'seam', 'flare', 'projections', 'plug', 'picked', 'along']) C(`tacks:${k}`, { ...weldBase, ...welds[k], tacks: true });
for (const k of ['spots', 'seam', 'flare', 'projections']) C(`passes:${k}`, { ...weldBase, ...welds[k], passes: 3 });
for (const p of [1, 2, 10, 11, 0, 1.5, '2', null]) C('passes', { ...weldBase, passes: p });
for (const p of ['', 'stick', 'wire', 'tig', 'spot', 'laser', null, 3]) C('process', { ...weldBase, process: p, surface: false });
for (const p of [undefined, 1, 2, 3, 10, 11, 0, 1.5, 4]) C('pieces', { ...bases.split, pieces: p });
for (const p of ['none', 'peg', 'dowel', 'glue', null, undefined]) C('connector', { ...bases.split, connector: p });
for (const p of [1, 2, 3, 4, 5, 0, 1.5]) C('perFace', { ...bases.split, perFace: p });
for (const m of ['translate', 'points', 'rotate', 'align', 'frames', 'space', 'zip']) C('mode', { ...bases.movebody, mode: m });
for (const m of ['translate', 'frames']) { const f = { ...bases.movebody, mode: m }; for (const k of ['ox', 'oy', 'oz', 'rx', 'ry', 'rz', 'offset', 'slide', 'byPoints', 'gap', 'align', 'lines', 'fromFrame', 'toFrame', 'planes']) delete f[k]; C(`mode-bare:${m}`, f); }
for (const k of ['ox', 'rx', 'dx', 'angle', 'gap']) for (const v of [3600, 3601, -3600, 1e6, 1e6 + 1, -1e6 - 1, 'x', null]) C(`range:${k}`, { ...bases.movebody, [k]: v });
for (const k of ['s', 'sx', 'sy', 'sz']) for (const v of [0, 1e-6, 1e-7, 1e6, 1e6 + 1, 'x', null]) C(`scale:${k}`, { ...bases.scalebody, [k]: v });
for (const k of ['draft', 'draftAt']) for (const v of [0, 30, 31, 'edge', 'root', 'x', null, 5]) C(`webdraft:${k}`, { ...bases.web, [k]: v });
for (const v of [{ ...bases.web, draft: 5, draftAt: undefined }, { ...bases.web, draft: undefined, draftAt: 'edge' }]) C('webdraft2', v);
for (const type of [undefined, 'zip', 'extrude', 'lpattern']) C('type', { ...bases.removebody, type });
// two names: the message carries it
C('name-other', { ...bases.removebody, bodies: ['f9'] }, 'Cut 2');
C('name-other2', { ...bases.weld, leg: 0 }, 'Weld "1"');
console.error(`cases: ${cases.length}`);
const shard = Number(process.argv[3] || 0);
console.log(JSON.stringify({ cases: cases.filter((_, i) => i % 8 === shard) }));
