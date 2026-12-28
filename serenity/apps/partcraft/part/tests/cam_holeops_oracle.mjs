// The Node oracle for cam-holeops.js (PartCraft 0.17.0): holeGroups and holeOps (with isDrill, takenBy and freshTool behind
// them). The JS runs unchanged (imports of the real cam.js, cam-tools.js, cam-cycle.js and cam-holes.js). New operations get
// random ids in the JS: the ids are dropped from both sides. Writes tests/data/cam_holeops_oracle.json, read by
// tests/cam_holeops_oracle.rs.
//   node tests/cam_holeops_oracle.mjs /path/to/apps-src/partcraft-0.17.0/app tests/data/cam_holeops_oracle.json
import { readFileSync, writeFileSync } from 'node:fs';
const [appArg, outArg] = process.argv.slice(2);
if (!appArg || !outArg) { console.error('usage: node cam_holeops_oracle.mjs <app dir> <out.json>'); process.exit(2); }
const appDir = new URL(appArg.endsWith('/') ? appArg : appArg + '/', 'file:///');
const langDir = new URL('../lang/', import.meta.url);
const I18N = await import(new URL('i18n.js', appDir).href);
I18N.init({ locale: 'en', strings: { ...JSON.parse(readFileSync(new URL('0.14.0/en.json', langDir), 'utf8')), ...JSON.parse(readFileSync(new URL('en.json', langDir), 'utf8')) } });
const H = await import(new URL('cam-holeops.js', appDir).href);
const T = await import(new URL('cam-tools.js', appDir).href);
const enc = (v) => JSON.parse(JSON.stringify(v, (k, x) => (x === undefined ? '$undef' : typeof x === 'number' && !Number.isFinite(x) ? (Number.isNaN(x) ? '$NaN' : x > 0 ? '$Inf' : '$-Inf') : x)) ?? 'null');
const cases = [];
const run = (fn, input, f) => { let out; try { out = { ok: f() }; } catch (e) { out = { error: e.message }; } cases.push({ fn, input: enc(input), out: enc(out) }); };
const noId = (o) => { const { id, ...rest } = o; return rest; };

const holeSets = {
  mixed: [{ d: 6, top: 10, bottom: 0, through: true, face: 0 }, { d: 6.0004, top: 10, bottom: 0, through: true, face: 1 }, { d: 3.3, top: 10, bottom: 4, through: false, face: 2 }, { d: 8.5, top: 12, bottom: 2, through: false, face: 3 }, { d: 8.5, top: 12, bottom: 7, through: true, face: 4 }, { d: 20, top: 10, bottom: -20, through: false }],
  deep: [{ d: 2, top: 10, bottom: -30, through: false, face: 0 }, { d: 5, top: 10, bottom: -3, through: true, face: 1 }],
  nofaces: [{ d: 4, top: 5, bottom: 0, through: false }, { d: 4.0001, top: 5, bottom: 0, through: false }],
  many: Array.from({ length: 70 }, (_, i) => ({ d: 1 + i * 0.5, top: 10, bottom: i % 3 ? 0 : -5, through: i % 4 === 0, face: i })),
  empty: [],
  odd: [{ d: 6, top: 3, bottom: 7, through: false, face: 0 }, { d: 6.0005, top: 'x', bottom: 1, through: true, face: 1 }],
};
run('holeSets', {}, () => holeSets);
const lib = (d, extra = {}) => T.newTool('drill', { d, fluteLen: 40, ...extra });
const toolSets = {
  none: { tools: [], library: [] },
  study: { tools: [{ ...lib(6), id: 't1', number: 1 }, { ...lib(3.3), id: 't2', number: 2 }], library: [] },
  library: { tools: [], library: [lib(8.5), lib(5.005), lib(2, { fluteLen: 8 })] },
  both: { tools: [{ ...lib(6.005), id: 't1', number: 4 }, { ...T.newTool('flat', { d: 6 }), id: 't9', number: 9 }], library: [lib(6), lib(8.5)] },
};
run('toolSets', {}, () => toolSets);
const dOp = (params, extra = {}) => ({ id: 'x' + Math.random(), type: 'drill', name: 'D', tool: 't1', suppressed: false, geo: { faces: [] }, params, ...extra });
const opSets = {
  none: [],
  byRange: [dOp({ diaMin: 5.9, diaMax: 6.1 })],
  byDia: [dOp({ diameter: 3.3 })],
  byFaces: [dOp({}, { geo: { faces: [{ name: '2' }] } }), dOp({}, { geo: { faces: [{ name: '3' }, { name: '4' }] } })],
  tapped: [dOp({ diaMin: 5.9, diaMax: 6.1, cycle: 'tap' }), dOp({ diameter: 3.3, cycle: 'ream' }), dOp({ diameter: 8.5, cycle: 'bore' })],
  suppressed: [dOp({ diameter: 3.3 }, { suppressed: true }), { ...dOp({ diameter: 8.5 }), type: 'pocket' }],
  sideB: [dOp({ diameter: 3.3 }, { side: 'b' }), dOp({ diameter: 6 })],
  bad: [dOp({ diaMin: 9, diaMax: 3 }), dOp({ diaMin: 0, diaMax: 7 })],
  noparams: [{ id: 'z', type: 'drill', suppressed: false }],
};
run('opSets', {}, () => opSets);
const faceOf = (r) => Number(r.name);
for (const hs of Object.keys(holeSets)) for (const ts of Object.keys(toolSets)) {
  for (const os of ['none', 'byRange', 'byFaces', 'tapped', 'sideB']) {
    for (const side of [undefined, 'b']) {
      if (ts !== 'both' && ts !== 'none' && os !== 'none' && hs !== 'mixed') continue;
      if (hs === 'many' && !(ts === 'none' && os === 'none' && !side)) continue;
      run('holeGroups', { hs, ts, os, side, stockTop: hs === 'mixed' ? 14 : undefined, faceOf: os === 'byFaces' }, () => {
        const o = { ...(hs === 'mixed' ? { stockTop: 14 } : {}), ...(side ? { side } : {}), ...(os === 'byFaces' ? { faceOf } : {}) };
        const g = H.holeGroups(holeSets[hs], toolSets[ts].tools, toolSets[ts].library, opSets[os], o);
        return { groups: g.map((x) => ({ ...x, tool: { from: x.tool.from, tool: x.tool.from === 'new' ? noId(x.tool.tool) : x.tool.tool } })), left: g.left };
      });
    }
  }
}
for (const os of ['byDia', 'suppressed', 'bad', 'noparams']) run('holeGroups', { hs: 'mixed', ts: 'both', os }, () => { const g = H.holeGroups(holeSets.mixed, toolSets.both.tools, toolSets.both.library, opSets[os]); return { groups: g.map((x) => ({ ...x, tool: { from: x.tool.from, tool: x.tool.from === 'new' ? noId(x.tool.tool) : x.tool.tool } })), left: g.left }; });
// no faceOf given but faces picked
run('holeGroups', { hs: 'mixed', ts: 'none', os: 'byFaces', nofaceOf: true }, () => { const g = H.holeGroups(holeSets.mixed, [], [], opSets.byFaces); return g.map((x) => x.done); });
// holeOps
const studies = {
  empty: { tools: [], ops: [] },
  some: { tools: [{ id: 'hd1', number: 3 }, { id: 'hd2', number: 7 }, { id: 'tX', number: 12 }], ops: [{ name: 'Drill 6' }, { name: 'Drill 6 (2)' }] },
  nonum: { tools: [{ id: 'a' }, { id: 'b' }], ops: [] },
  big: { tools: [{ id: 'z', number: 998 }], ops: [] },
};
run('studies', {}, () => studies);
for (const [hs, ts, st, pick] of [['mixed', 'none', 'empty', [0, 1, 2, 3]], ['mixed', 'both', 'some', [0, 1, 2, 3]], ['mixed', 'library', 'some', [1, 2]], ['deep', 'none', 'empty', [0, 1]], ['deep', 'none', 'big', [0, 1]], ['mixed', 'both', 'nonum', []], ['mixed', 'study', 'empty', [0, 1, 2, 3, 4]], ['nofaces', 'none', 'some', [0]], ['many', 'none', 'empty', [0, 5, 10, 59, 61]]]) run('holeOps', { hs, ts, st, pick }, () => {
  const groups = H.holeGroups(holeSets[hs], toolSets[ts].tools, toolSets[ts].library, []);
  const r = H.holeOps(groups, pick, studies[st]);
  return { tools: r.tools, ops: r.ops.map(noId), ng: groups.length };
});
run('holeOps', { hs: 'mixed', ts: 'none', st: 'empty', pick: 'set' }, () => { const groups = H.holeGroups(holeSets.mixed, [], [], []); const r = H.holeOps(groups, new Set([0, 2]), studies.empty); return { tools: r.tools, ops: r.ops.map(noId), ng: groups.length }; });
writeFileSync(outArg, JSON.stringify(cases));
console.log(cases.length, 'cases');
