// The Node oracle for wall-host.js and wall-stack-model.js (BimCraft 0.17.0), the writers: hostWallOn, setHostValues, setFree, carryHosts, followHosts,
// hostSnapshot / keepHosted / syncRepeats (as op() runs them), stackSnapshot / keepStacks / stackHost / stackMoveOpening / carryStacks, readNiches.
// model-ops.js is loaded with its `op` replaced by one that takes the caller's writer and runs ONLY what op() runs for these two files (the snapshots,
// the change, keepStacks, keepHosted); the other follow-ups are other modules'. Each scenario runs its steps in ONE change on a copy of a base model of
// tests/data/wall_write_bases_oracle.json and records what every step returned or threw and every line that changed.
//   node tests/wall_host_ops_oracle.mjs <out-dir> <scratch-dir> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs'; import { pathToFileURL } from 'node:url';
import { boot, clean } from './wall_e_common.mjs';
const B = await boot(process.argv[4]);
const { imp } = B;
const MW = await imp('model-walls.js'), OPN = await imp('model-openings.js');
const scratch = process.argv[3];
const url = (f) => pathToFileURL(path.join(B.APP, f)).href;
const maps = {};
const rewrite = (file, edit) => {
  let src = fs.readFileSync(path.join(B.APP, file), 'utf8');
  src = edit(src);
  src = src.replace(/(from|import) '\.\/([^']+)'/g, (m, k, f) => `${k} '${maps[f] || url(f)}'`);
  const out = path.join(scratch, '_h_' + file.replace('.js', '') + '17.mjs'); fs.writeFileSync(out, src);
  return out;
};
const ownOp = `export function op(fn) { return (w) => { const stacks = stackSnapshot(w), hosts = hostSnapshot(w); const result = fn(w); keepStacks(w, stacks, { afterWallMove: (...a) => afterWallMove(...a), settle: (...a) => settle(...a) }); keepHosted(w, hosts, { afterWallMove: (...x) => afterWallMove(...x), settle: (...x) => settle(...x) }); return result; }; }\nconst storeyId`;
const opsPath = path.join(scratch, '_h_model-ops17.mjs'), hostPath = path.join(scratch, '_h_wall-host17.mjs'), stackPath = path.join(scratch, '_h_wall-stack-model17.mjs'), shapePath = path.join(scratch, '_h_wall-shape17.mjs');
maps['model-ops.js'] = pathToFileURL(opsPath).href; maps['wall-host.js'] = pathToFileURL(hostPath).href; maps['wall-stack-model.js'] = pathToFileURL(stackPath).href; maps['wall-shape.js'] = pathToFileURL(shapePath).href;
rewrite('model-ops.js', (s) => { const a = s.indexOf('export function op(fn) {'), b = s.indexOf('const storeyId'); return s.slice(0, a) + ownOp + s.slice(b + 'const storeyId'.length) + '\nexport { settle, afterOpenings };'; });
fs.renameSync(path.join(scratch, '_h_model-ops17.mjs'), opsPath);
rewrite('wall-host.js', (s) => s + '\nexport { marked, dropRepeats };');
rewrite('wall-stack-model.js', (s) => s);
rewrite('wall-shape.js', (s) => s.replace("import { op } from './model-ops.js';", 'const op = (fn) => (w) => fn(w);'));
const OPS = await import(maps['model-ops.js']), WH = await import(maps['wall-host.js']), SM = await import(maps['wall-stack-model.js']), WS = await import(maps['wall-shape.js']);
const bases = JSON.parse(fs.readFileSync(path.join(path.dirname(new URL(import.meta.url).pathname), 'data/wall_write_bases_oracle.json'), 'utf8')).info;
const out = process.argv[2]; fs.mkdirSync(out, { recursive: true });
const { val } = await imp('ifc-util.js');

const END = 'ENDSEC;\nEND-ISO';
const pin = (text, id) => text.replace(END, `#90000=IFCPROPERTYSINGLEVALUE('Pinned',$,IFCBOOLEAN(.T.),$);\n#90001=IFCPROPERTYSET('0Pin0000000000000001',$,'CadCraft_Pin',$,(#90000));\n#90002=IFCRELDEFINESBYPROPERTIES('0Pin0000000000000002',$,$,$,(#${id}),#90001);\n` + END);
// fresh guids (the steps keepStacks makes) are named by the order they were made in
const label = (ctx, i) => { const known = new Set([...i.walls, ...ctx.made]); const seen = []; return (g) => { if (g === undefined || g === null || g === '') return g; if (known.has(g)) return g; let k = seen.indexOf(g); if (k < 0) { seen.push(g); k = seen.length - 1; } return '?' + k; }; };
const view = (w, ctx, i) => { const L = label(ctx, i); return MW.readWalls(w).map((x) => ({ guid: L(x.guid), a: x.a, b: x.b, bulge: x.bulge || 0, height: x.height, baseOffset: x.baseOffset, typeKey: x.typeKey, topLevel: x.topLevel || '', hostTie: x.hostTie ? { ...x.hostTie, host: L(x.hostTie.host) } : null, stack: x.stackMark ? { ...x.stackMark, id: L(x.stackMark.id) } : null })); };
const fresh = (n) => '0HostOra' + String(n).padStart(14, '0');
const run = (w, s, i, ctx) => {
  const g = (x) => {
    if (x && typeof x === 'object' && 'step' in x) { const base = g(x.step[0]); const st = MW.readWalls(w).filter((y) => y.stackMark?.id === base).sort((p, q) => p.stackMark.k - q.stackMark.k); return st[x.step[1]]?.guid; }
    return typeof x === 'number' ? (x >= 100 ? ctx.made[x - 100] : i.walls[x]) : x;
  };
  switch (s.fn) {
    case 'addwall': {
      const guid = fresh(ctx.made.length + 1);
      const r = MW.addWall(w, { storey: i.levels[s.storey || 0].id, a: s.a, b: s.b, typeKey: s.type || 'ext-2x6', guid, ...(s.more || {}) }); ctx.made.push(guid);
      return { guid: val(r.guid ?? guid) };
    }
    case 'host': { const r = WH.hostWallOn(g(s.wall), g(s.host), s.face)(w); return { id: r.id, ids: r.ids }; }
    case 'vals': { const r = WH.setHostValues(g(s.wall), s.ch)(w); return { id: r.id, ids: r.ids }; }
    case 'free': { const r = WH.setFree(s.walls.map(g))(w); return { id: r.id ?? null, ids: r.ids }; }
    case 'upd': { return OPS.op((w) => { const before = MW.readWalls(w), ops0 = OPN.readOpenings(w, null, before); const r = MW.updateWall(w, g(s.wall), s.changes, s.opts || {}); OPS.afterWallMove(w, before, ops0, r.guids, false); return r.guids; })(w); }
    case 'del': { OPS.op((w) => { MW.deleteWalls(w, s.walls.map(g)); })(w); return null; }
    case 'addOpen': { const r = OPS.op((w) => WS.addWallOpening({ ...s.spec, wall: g(s.wall) })(w))(w); ctx.opens.push([...r.made.keys()][0]); return { id: r.id, ids: r.ids }; }
    case 'changeOpen': { const r = OPS.op((w) => WS.changeWallOpening(ctx.opens[s.open], s.ch)(w))(w); return { id: r.id, ids: r.ids }; }
    case 'removeOpen': { const r = OPS.op((w) => WS.removeWallOpenings([ctx.opens[s.open]])(w))(w); return { id: r.id, ids: r.ids }; }
    case 'followHosts': { const w2 = w; const walls = MW.readWalls(w2), here = new Set(walls.map((x) => x.guid)); const lost = walls.filter((x) => x.hostTie && !here.has(x.hostTie.host)); if (!lost.length) return { wrote: false }; WH.followHosts(B.WebIFC, w.api, w.mid); return { wrote: true }; }
    case 'carry': {
      const before = MW.readWalls(w), pairs = new Map(s.pairs.map(([a, b]) => [g(a), g(b)]));
      WH.carryHosts(w, before, pairs); SM.carryStacks(w, before, pairs); return null;
    }
    case 'tie': { const walls = MW.readWalls(w), x = walls.find((y) => y.guid === g(s.wall)), h = walls.find((y) => y.guid === g(s.host)); WH.writeTie(w, x.id, WH.tieFrom(h, x)); return null; }
    case 'regen': return MW.regenWalls(w, i.levels[s.storey || 0].id, s.force ? s.force.map(g) : undefined);
    case 'types': { SM.writeStackTypes(w, s.types); return null; }
    case 'mark': { OPS.op((w) => SM.markStacksIn(w, s.walls.map(g), s.type))(w); return null; }
    case 'stackHost': { const r = SM.stackHost(w, { ...s.spec, wall: g(s.spec.wall) }); return r; }
    case 'stackMove': { const o = OPN.readOpenings(w, null, MW.readWalls(w)); const r = SM.stackMoveOpening(w, s.guid ?? o[s.open].guid, { ...s.ch, ...(s.ch.wall !== undefined ? { wall: g(s.ch.wall) } : {}) }); return r; }
    case 'niches': return OPN.readNiches(w).map((n) => ({ id: n.id, wall: n.wall, offset: n.offset, width: n.width, height: n.height, sill: n.sill, depth: n.depth, face: n.face, foreign: !!n.foreign }));
    case 'read': return { walls: view(w, ctx, i), opens: WS.readWallOpenings(w).map((o) => ({ wall: o.wall, offset: o.offset, width: o.width, height: o.height, sill: o.sill, from: o.from || '' })) };
    default: throw new Error('unknown step ' + s.fn);
  }
};
// the GlobalIds the writer draws are the same ones the Rust side draws: crypto.getRandomValues gives the stream of mulberry32 (seed 1), one byte per draw
let seed = 1;
const mul = () => { seed = (seed + 0x6D2B79F5) | 0; const a = seed; let t = Math.imul(a ^ (a >>> 15), 1 | a); t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t; return (t ^ (t >>> 14)) >>> 0; };
Object.defineProperty(globalThis, 'crypto', { configurable: true, value: { getRandomValues: (b) => { for (let k = 0; k < b.length; k++) b[k] = mul() & 255; return b; } } });
const scenarios = [];
const sc = async (name, base, steps, { pinWall = null } = {}) => {
  const i = bases[base]; const text = pinWall !== null ? pin(i.text, i.wallIds[pinWall]) : i.text;
  const ctx = { made: [], opens: [] };
  const o = await B.runOp(name, text, (w) => {
    seed = 1;
    const results = [];
    for (const s of steps) { try { results.push({ ok: clean(run(w, s, i, ctx)) ?? null }); } catch (e) { results.push({ threw: String(e.message) }); } }
    return { results };
  });
  scenarios.push({ name, base, pinWall, steps, op: o });
};
const R = { fn: 'read' };
const FIN = (a, b, extra) => ({ fn: 'addwall', a, b, type: 'int-2x4', ...(extra || {}) });
const H = (wall, host, face) => ({ fn: 'host', wall, host, face });
const ok = { offset: 1000, width: 900, height: 1200, sill: 900 };
const AO = (wall, spec) => ({ fn: 'addOpen', wall, spec });
// walls 0..4 of 'open': 0 (0,0)-(6000,0); 1 (6000,0)-(6000,4000); 2 (6000,4000)-(2000,4000); 3 (2000,4000)-(2000,1000); 4 (3000,0)-(3000,3000)
await sc('host-on', 'open', [FIN([1000, 300], [3000, 300]), H(100, 0, 'left'), R, FIN([1000, -300], [3000, -300]), H(101, 0, 'right'), R]);
await sc('host-on-errors', 'open', [H(0, 0, 'left'), H('nope', 0, 'left'), H(0, 'nope', 'left'), H(0, 5, 'left'), FIN([100, 100], [200, 100], { storey: 1 }), H(100, 0, 'left'), FIN([0, 300], [2000, 300]), H(101, 100, 'left'), H(100, 101, 'left'), H(5, 6, 'left')]);
await sc('host-short', 'open', [FIN([1000, 500], [1030, 500], { more: {} }), H(100, 0, 'left'), FIN([0, 300], [6000, 300]), H(101, 0, 'left'), R]);
await sc('host-across', 'open', [FIN([-500, 300], [100, 300]), H(100, 0, 'left'), FIN([5800, 300], [6500, 300]), H(101, 0, 'left'), FIN([100, 1000], [100, 2000]), H(102, 0, 'left'), R]);
await sc('host-curved', 'open', [FIN([1000, 300], [3000, 300], { more: { bulge: 0.2 } }), H(100, 0, 'left'), H(5, 0, 'left')]);
await sc('host-vals', 'open', [FIN([1000, 300], [3000, 300]), H(100, 0, 'left'), { fn: 'vals', wall: 100, ch: { gap: 20 } }, R, { fn: 'vals', wall: 100, ch: { start: 500, end: 1000 } }, R, { fn: 'vals', wall: 100, ch: { face: 'right' } }, R,
  { fn: 'vals', wall: 100, ch: { gap: NaN } }, { fn: 'vals', wall: 100, ch: { start: 5000, end: 5000 } }, { fn: 'vals', wall: 0, ch: { gap: 1 } }, { fn: 'vals', wall: 'nope', ch: {} }, { fn: 'vals', wall: 100, ch: { start: 1e999 } }]);
await sc('host-free', 'open', [FIN([1000, 300], [3000, 300]), H(100, 0, 'left'), { fn: 'free', walls: [100, 0, 'nope'] }, R, { fn: 'free', walls: [] }]);
await sc('host-follow-move', 'open', [FIN([1000, 300], [3000, 300]), H(100, 0, 'left'), { fn: 'upd', wall: 0, changes: { a: [200, 0], b: [5500, 0] } }, R, { fn: 'upd', wall: 0, changes: { a: [0, 100], b: [5500, 600] } }, R]);
await sc('host-follow-flip', 'open', [FIN([1000, 300], [3000, 300]), H(100, 0, 'left'), { fn: 'upd', wall: 0, changes: { a: [6000, 0], b: [0, 0] } }, R]);
await sc('host-hosted-moved', 'open', [FIN([1000, 300], [3000, 300]), H(100, 0, 'left'), { fn: 'upd', wall: 100, changes: { a: [1500, 300], b: [3500, 300] } }, R, { fn: 'upd', wall: 100, changes: { a: [1500, 400], b: [3500, 400] } }, R, { fn: 'upd', wall: 100, changes: { typeKey: 'ext-2x6' } }, R]);
await sc('host-delete-host', 'open', [FIN([1000, 300], [3000, 300]), H(100, 0, 'left'), { fn: 'del', walls: [0] }, R, { fn: 'followHosts' }, R]);
await sc('host-delete-cover', 'open', [FIN([1000, 300], [3000, 300]), H(100, 0, 'left'), { fn: 'addwall', a: [0, 0], b: [6000, 0], type: 'ext-2x6' }, { fn: 'del', walls: [0] }, R]);
await sc('host-split', 'open', [FIN([1000, 300], [3000, 300]), H(100, 0, 'left'), { fn: 'upd', wall: 0, changes: { b: [4000, 0] } }, { fn: 'addwall', a: [4000, 0], b: [6000, 0], type: 'ext-2x6' }, R]);
await sc('host-repeat', 'open', [AO(0, ok), AO(0, { offset: 3500, width: 800, height: 1500, sill: 200, head: { kind: 'arch', rise: 200 } }), FIN([500, 300], [5500, 300]), H(100, 0, 'left'), R, { fn: 'changeOpen', open: 0, ch: { offset: 1500, width: 1000 } }, R,
  AO(0, { offset: 5000, width: 500, height: 900, sill: 900 }), R, { fn: 'removeOpen', open: 1 }, R, { fn: 'free', walls: [100] }, R]);
await sc('host-repeat-move', 'open', [AO(0, ok), FIN([500, 300], [5500, 300]), H(100, 0, 'left'), { fn: 'upd', wall: 0, changes: { a: [200, 0], b: [5800, 0] } }, R, { fn: 'upd', wall: 100, changes: { a: [800, 300], b: [4800, 300] } }, R]);
await sc('host-repeat-own', 'open', [FIN([500, 300], [5500, 300]), AO(100, { offset: 600, width: 700, height: 1000, sill: 800 }), AO(0, ok), H(100, 0, 'left'), R, { fn: 'del', walls: [0] }, R]);
await sc('host-chain', 'open', [FIN([500, 300], [5500, 300]), H(100, 0, 'left'), { fn: 'addwall', a: [1000, 600], b: [4000, 600], type: 'int-2x4' }, H(101, 100, 'left'), { fn: 'upd', wall: 0, changes: { a: [0, 200], b: [6000, 200] } }, R]);
await sc('host-carry', 'open', [FIN([1000, 300], [3000, 300]), H(100, 0, 'left'), { fn: 'addwall', a: [0, 3000], b: [6000, 3000], type: 'ext-2x6' }, { fn: 'addwall', a: [1000, 3300], b: [3000, 3300], type: 'int-2x4' }, { fn: 'carry', pairs: [[0, 102], [100, 103]] }, R, { fn: 'carry', pairs: [[100, 103]] }]);
await sc('host-pinned-command', 'open', [H(4, 1, 'left'), R], { pinWall: 4 });
await sc('host-pinned-follow', 'open', [{ fn: 'tie', wall: 4, host: 1 }, R, { fn: 'upd', wall: 1, changes: { a: [6000, 100], b: [6000, 3900] } }, R, { fn: 'upd', wall: 1, changes: { a: [6100, 0], b: [6100, 4000] } }, R], { pinWall: 4 });
await sc('host-tie-direct', 'open', [{ fn: 'tie', wall: 4, host: 1 }, R, { fn: 'upd', wall: 1, changes: { a: [6000, 100], b: [6000, 3900] } }, R, { fn: 'upd', wall: 4, changes: { a: [3500, 0], b: [3500, 3000] } }, R]);
await sc('host-ab', 'ab', [{ fn: 'addwall', a: [1000, 300], b: [3000, 300], type: 'int-2x4' }, H(100, 0, 'left'), { fn: 'upd', wall: 0, changes: { a: [500, 0] } }, R]);

// stacks: two steps of ext-2x6 (1200) and int-2x4 (the rest)
const ST = [{ id: 'st1', name: 'Two', align: 'center', steps: [{ typeKey: 'ext-2x6', height: 1200 }, { typeKey: 'int-2x4', height: null }] }, { id: 'st3', name: 'Three', align: 'exterior', steps: [{ typeKey: 'ext-2x6', height: 900 }, { typeKey: 'int-2x4', height: 600 }, { typeKey: 'ext-2x6', height: null }] }];
const STK = (type) => [{ fn: 'types', types: ST }, { fn: 'addwall', a: [500, 500], b: [3500, 500], type: 'ext-2x6' }, { fn: 'mark', walls: [100], type }];
await sc('curved-add', 'open', [{ fn: 'addwall', a: [500, 500], b: [3500, 500], type: 'ext-2x6', more: { bulge: 0.3 } }, R]);
await sc('curved-regen', 'open', [{ fn: 'addwall', a: [500, 500], b: [3500, 500], type: 'ext-2x6', more: { bulge: 0.3 } }, { fn: 'regen', force: [100] }, { fn: 'regen' }, { fn: 'regen', force: [5] }, R]);
await sc('curved-move-plain', 'open', [{ fn: 'addwall', a: [500, 500], b: [3500, 500], type: 'ext-2x6', more: { bulge: 0.3 } }, { fn: 'upd', wall: 100, changes: { b: [3500, 900] } }, R]);
await sc('stack-make', 'open', [...STK('st1'), R]);
await sc('stack-make-three', 'open', [...STK('st3'), R]);
await sc('stack-no-type', 'open', [{ fn: 'addwall', a: [500, 500], b: [3500, 500], type: 'ext-2x6' }, { fn: 'mark', walls: [100], type: 'nope' }, R]);
await sc('stack-move', 'open', [...STK('st1'), { fn: 'upd', wall: 100, changes: { a: [600, 500], b: [3600, 800] } }, R, { fn: 'upd', wall: { step: [100, 1] }, changes: { b: [3000, 800] } }, R]);
await sc('stack-height', 'open', [...STK('st1'), { fn: 'upd', wall: { step: [100, 1] }, changes: { height: 2000 } }, R, { fn: 'upd', wall: 100, changes: { baseOffset: 300 } }, R, { fn: 'upd', wall: 100, changes: { height: 800 } }, R]);
await sc('stack-retype-step', 'open', [...STK('st1'), { fn: 'upd', wall: 100, changes: { typeKey: 'cmu-8' } }, R]);
await sc('stack-delete-step', 'open', [...STK('st1'), { fn: 'del', walls: [{ step: [100, 1] }] }, R]);
await sc('stack-delete-all', 'open', [...STK('st3'), { fn: 'del', walls: [100, { step: [100, 1] }, { step: [100, 2] }] }, R]);
await sc('stack-side', 'open', [...STK('st1'), { fn: 'upd', wall: 100, changes: { extSide: 'right' } }, R, { fn: 'upd', wall: { step: [100, 1] }, changes: { justification: 'left' } }, R]);
await sc('stack-curved-make', 'open', [{ fn: 'types', types: ST }, { fn: 'addwall', a: [500, 500], b: [3500, 500], type: 'ext-2x6', more: { bulge: 0.3 } }, { fn: 'mark', walls: [100], type: 'st1' }, R]);
await sc('stack-curved-move', 'open', [{ fn: 'types', types: ST }, { fn: 'addwall', a: [500, 500], b: [3500, 500], type: 'ext-2x6', more: { bulge: 0.3 } }, { fn: 'mark', walls: [100], type: 'st1' }, { fn: 'upd', wall: 100, changes: { b: [3500, 900] } }, R]);
await sc('stack-corner', 'open', [...STK('st1'), { fn: 'addwall', a: [3500, 500], b: [3500, 2500], type: 'ext-2x6' }, { fn: 'mark', walls: [101], type: 'st1' }, R]);
await sc('stack-tee', 'open', [...STK('st1'), { fn: 'addwall', a: [2000, 500], b: [2000, 2500], type: 'ext-2x6' }, { fn: 'mark', walls: [101], type: 'st1' }, R]);
await sc('stack-openings', 'open', [...STK('st1'), AO(100, { offset: 500, width: 700, height: 600, sill: 200 }), R, AO(100, { offset: 1500, width: 700, height: 1000, sill: 900 }), { fn: 'niches' }]);
await sc('stack-host', 'open', [...STK('st1'),
  { fn: 'stackHost', spec: { wall: 100, typeKey: 'door-single', offset: 500 } }, { fn: 'stackHost', spec: { wall: 100, typeKey: 'window-single', sill: 1300, height: 600, offset: 700 } }, { fn: 'stackHost', spec: { wall: 100, typeKey: 'window-single', sill: 1100, height: 400 } },
  { fn: 'stackHost', spec: { wall: { step: [100, 1] }, typeKey: 'door-single', offset: 100, width: 800 } }, { fn: 'stackHost', spec: { wall: 100, typeKey: 'window-single', sill: 900, height: 1500 } }, { fn: 'stackHost', spec: { wall: 0, typeKey: 'door-single', offset: 5 } },
  { fn: 'stackHost', spec: { wall: 'nope', typeKey: 'door-single' } }, { fn: 'stackHost', spec: { wall: 100, typeKey: 'bogus', sill: 1300 } }]);
await sc('stack-move-opening', 'open', [...STK('st1'), AO(100, { offset: 500, width: 700, height: 600, sill: 100 }), { fn: 'stackMove', guid: 'nope', ch: { offset: 5 } }, { fn: 'stackMove', guid: 'nope', ch: {} }]);
await sc('stack-carry', 'open', [...STK('st1'), { fn: 'addwall', a: [0, 3000], b: [3000, 3000], type: 'ext-2x6' }, { fn: 'addwall', a: [0, 3000], b: [3000, 3000], type: 'int-2x4' }, { fn: 'carry', pairs: [[100, 101], [{ step: [100, 1] }, 102]] }, R, { fn: 'carry', pairs: [[100, 101]] }]);
await sc('stack-pinned', 'open', [...STK('st1'), R]);
await sc('niches-foreign', 'open', [{ fn: 'niches' }]);

const info = Object.fromEntries(Object.entries(bases).map(([k, v]) => [k, { walls: v.walls, levels: v.levels, wallIds: v.wallIds }]));
for (const [f, re] of Object.entries({ wall_host_ops_oracle: /^host-/, wall_stack_ops_oracle: /^(stack|niches|curved)/ })) {
  fs.writeFileSync(path.join(out, f + '.json'), JSON.stringify({ info, scenarios: scenarios.filter((n) => re.test(n.name)) }));
  console.log(f, fs.statSync(path.join(out, f + '.json')).size);
}
console.log('threw', scenarios.filter((n) => n.op.threw).map((n) => n.name + ':' + n.op.threw).join(' | '));
for (const n of scenarios) { const r = n.op.result?.results || []; console.log(n.name.padEnd(24), r.map((x) => (x.threw ? 'E[' + x.threw.slice(0, 20) + ']' : 'ok')).join(' ')); }
