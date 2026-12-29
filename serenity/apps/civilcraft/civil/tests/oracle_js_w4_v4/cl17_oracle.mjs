// APP=<0.17.0 app folder> node --import ./loader.mjs cl17_oracle.mjs > ../data/clean17_oracle.json   (APP defaults to ./app)
// line-limits.js (cleanPlace, cleanTie, cleanLimits, cleanRuled), offset-alignment.js cleanOffsetAlignment (lim, tie, stn, stroke, style),
// featureline.js cleanFeature (shape, was, style, shared, link, ruled, slopeFrom, src) and feature-groups.js cleanGroup (ix groups).
import { resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import { readFileSync } from 'node:fs';
const APP = resolve(process.env.APP || './app');
const imp = (f) => import(pathToFileURL(resolve(APP, f)).href);
const I = await imp('i18n.js'); I.init({ strings: JSON.parse(readFileSync(resolve(APP, 'lang/en.json'), 'utf8')) });
const LL = await imp('line-limits.js'), OA = await imp('offset-alignment.js'), FL = await imp('featureline.js'), FG = await imp('feature-groups.js');
const places = ['start', 'end', 'mid', 5, null, undefined, [], { sta: 5 }, { sta: 1e10 }, { sta: 'x' }, { sta: NaN }, { opp: [['rt1', 'start'], ['rt2', 'end'], ['al3', 'start'], ['rt4', 'mid'], 'x'] }, { opp: [['rt1', 'start']], pick: 'max', d: 4 }, { opp: [] }, { opp: [['rt5', 'end']], pick: 'other', d: 1e12 },
  { opp: Array.from({ length: 12 }, (_, i) => ['rt' + i, 'end']) }, { x: 'al2' }, { x: 'oa7', near: { x: 1, y: 2 }, d: 0 }, { x: 'al2', near: { x: 'a', y: 2 } }, { x: 'al2', near: null, d: -3 }, { x: 'F1' }, { x: '7' }, { x: 'al2', d: 1e12 }, { x: 'a'.repeat(3) + '1'.repeat(17) }, { y: 1 }, {}];
const out = {};
out.place = places.map((p) => ({ in: p === undefined ? '$undef' : p, out: LL.cleanPlace(p) ?? null }));
const ties = [{ x: 'al2', sta: 100 }, { x: 'al2', sta: 'x' }, { x: 'al2', near: { x: 1, y: 2 }, sta: -5 }, { x: 'f1', sta: 1 }, { sta: 1 }, null, 5, { x: 'al2' }, { x: 'al2', sta: 1e10 }, { x: 'rt2', near: { x: 1 }, sta: 3, d: 4 }];
out.tie = ties.map((p) => ({ in: p, out: LL.cleanTie(p) ?? null }));
const lims = [{ from: 'start', to: 'end' }, { from: { x: 'al2', d: -20 } }, { to: { sta: 5 } }, { from: 'mid', to: 3 }, null, 5, {}, { from: { opp: [['rt1', 'end']] }, to: { x: 'oa1' } }];
out.limits = lims.map((p) => ({ in: p, out: LL.cleanLimits(p) ?? null }));
const ruleds = [{ a: { on: 'al1', at: 'start' }, b: { on: 'rt1', at: { sta: 3 } } }, { a: { on: 'al1', at: 'mid' } }, { b: { on: 'F1', at: 'end' } }, { a: { on: 'oa1', at: { x: 'al2', d: 2 } }, b: 7 }, {}, null, 'x', { a: { at: 'start' } }, { a: { on: 'al1' } }];
out.ruled = ruleds.map((p) => ({ in: p, out: LL.cleanRuled(p) ?? null }));
const pt = (x, y) => ({ x, y, z: 1 });
const oas = [
  { id: 'oa1', name: 'A', parent: 'a1', hz: [{ sta: 0, off: 5 }], lim: { from: 'start', to: { x: 'a2', d: 3 } }, tie: { x: 'a2', sta: 40, near: { x: 4, y: 5 } }, stn: true, stroke: 2, es: 'Road', existing: true },
  { id: 'oa2', parent: 'a1', hz: [{ sta: 0, off: 5 }], lim: { from: 'x' }, tie: { x: 'f1', sta: 1 }, stn: 1, stroke: 0.01 },
  { id: 'oa3', parent: 'a1', hz: [{ sta: 0, off: 5 }], stroke: 0.05, lim: { to: { sta: 5 } }, existing: 1, es: 5 },
  { id: 'oa4', parent: 'a1', hz: [{ sta: 0, off: 5 }], stroke: 1e5 + 1 }, { id: 'oa5', parent: 'a1', hz: [{ sta: 0, off: 5 }], stroke: 1e5, from: 3, to: 2, on: false, start: 7 },
  { id: 'bad', parent: 'A1', hz: [{ sta: 0, off: 5 }] }, { id: 'oa6', parent: 'a1', hz: [] },
];
out.offset = oas.map((p) => ({ in: p, out: OA.cleanOffsetAlignment(p) ?? null }));
const feats = [
  { id: 'f1', name: ' L ', pts: [pt(0, 0), pt(10, 0)], closed: false, shape: 'rect', construction: true, was: 'design', es: 'Edge', existing: true, shared: { uuid: 'ABCDEF01-2345-6789-abcd-ef0123456789', revision: 3 }, link: { src: 'feature', as: 'outline', at: 'deadbeef', feature: 'f9' },
    ruled: { a: { on: 'a1', at: { sta: 4 } } }, slopeFrom: { source: 'f2', side: -1, from: 0, to: 'end', slope0: 2, slope1: 3, surface: 'fg', make: 'area' }, src: { tool: 'long', id: 'oa3', name: 'x', a: 1, side: -1, mode: 'grade', profile: 'fg', ivOn: true } },
  { id: 'f2', pts: [pt(0, 0), pt(10, 0)], shape: 'blob', construction: false, was: 'eg', shared: { uuid: 'zz', revision: 3 }, link: { src: 'nope' }, ruled: { a: { on: 'F1', at: 'start' } }, slopeFrom: { source: 'x' }, src: { tool: 'nope', id: 'x' } },
  { id: 'f3', pts: [pt(0, 0), pt(10, 0)], construction: true, was: 'pad', shared: { uuid: '11111111-2222-3333-4444-555555555555', revision: 0 }, shape: 'circle' },
  { id: 'f4', pts: [pt(0, 0), pt(10, 0)], shared: { uuid: '11111111-2222-3333-4444-555555555555', revision: 1.5 }, shape: 'polyline', ruled: { b: { on: 'rt2', at: 'end' } }, src: { tool: 'offset', id: 'oa9', mode: 'slope', slope: 4, dz: 1e10 } },
  { id: 'f5', pts: [pt(0, 0)], shape: 'line' },
  { id: 'x', pts: [pt(0, 0), pt(10, 5), pt(10, 10)], closed: true, shape: 'arc', link: { src: 'gis', gis: { layer: 'L1', i: 2, handle: 'a1f' }, at: '0123abcd' } },
];
out.feature = feats.map((p) => { const c = FL.cleanFeature(p, 'm'); return { in: p, out: c }; });
const groups = [
  { id: 'fg1', name: 'G', members: [{ kind: 'line', id: 'f1' }, { kind: 'offset', id: 'oa1', from: 'start', meet: 'a2' }, { kind: 'curve', id: 'rt1' }, { kind: 'offset', id: 'rt2' }, { kind: 'offset', id: 'f3' }, { kind: 'point', id: ' 12 ' }, { kind: 'template', id: 'ft2' }, { kind: 'zzz', id: 'f1' }, { kind: 'line', id: 'f1' }, { kind: 'offset', id: 'oa1', plan: true }], boundary: 'f9' },
  { id: 'fg2', ix: true, name: 'Ix', members: [{ kind: 'line', id: 'f1', plan: true }, { kind: 'offset', id: 'oa1', from: { x: 'a2', d: 1 }, to: 'end', meet: 'a5', plan: true }, { kind: 'offset', id: 'rt2' }, { kind: 'offset', id: 'f3' }, { kind: 'offset', id: 'a3', meet: 'bad!' }, { kind: 'curve', id: 'rt3', plan: false }, { kind: 'curve', id: 'oa4' }], holes: ['f1', 'f1', 'x', 'f2', 5], plan: true,
    def: { by: 'inters-addon', n: [1, 2], deep: { a: 1 } }, about: { type: 'cross', drive: 'right', n: 5, 'Bad': 'x', ok: 'a\u0001b', o: {}, toolongkeyxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx: 1 } },
  { id: 'fg3', ixg: true, name: 'Ixg', members: [{ kind: 'offset', id: 'oa1' }, { kind: 'line', id: 'f2' }], holes: ['f5'], plan: true, def: { by: 'a' }, about: { a: 'b' } },
  { id: 'fg4', ix: true, ixg: true, members: [], holes: [], def: { by: 'X' }, boundary: 'f2' },
  { id: 'fg5', ix: true, members: [], holes: ['x'], def: { by: 'ok-name', t: 'y'.repeat(400001) } },
  { id: 'bad', name: '', members: 5 }, null, 7,
];
out.group = groups.map((p) => ({ in: p?.def?.t ? { ...p, def: { ...p.def, t: '$long:' + p.def.t.length } } : p, out: FG.cleanGroup(p) ?? null }));
console.log(JSON.stringify(out, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? '$' + (Number.isNaN(v) ? 'NaN' : v > 0 ? 'Inf' : '-Inf') : v === undefined ? '$undef' : v)));
