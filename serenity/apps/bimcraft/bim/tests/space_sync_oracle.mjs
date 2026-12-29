// The Node oracle for rooms, floors and ceilings (model-slabs.js syncDerived and its writers, space-boundaries.js, room-bounds.js separatorLines, and
// model-rooms.js planLoops with lines / the near-touch weld, BimCraft 0.17.0) on models that already HAVE closed rooms, floors and ceilings. The bases are
// made by the release's own tools (full ops: drawWalls, placeFloor, placeCeiling, the room separator); each scenario then runs its steps as ONE change on
// a copy, as the bodies of the model-ops.js ops WITHOUT their follow-ups, and records what each step returned or threw and every line that changed.
// The GlobalIds the writer draws are the Rust side's mulberry32 stream (seed 1, reset for each scenario).
//   node tests/space_sync_oracle.mjs <out-dir> <scratch-dir> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs'; import { pathToFileURL } from 'node:url';
import { boot, clean, quiet } from './wall_e_common.mjs';
const B = await boot(process.argv[4]);
const { imp, load, ModelWriter } = B;
const MW = await imp('model-walls.js'), LV = await imp('model-levels.js'), MS = await imp('model-slabs.js'), RB = await imp('room-bounds.js'), MR = await imp('model-rooms.js');
const ARC = await imp('model-arcs.js'), OPS = await imp('model-ops.js'), N = await imp('new-model.js'), WT = await imp('wall-tools.js'), OPN = await imp('model-openings.js'), { val } = await imp('ifc-util.js');
{
  const src = fs.readFileSync(path.join(B.APP, 'model-ops.js'), 'utf8').replace(/(from|import) '\.\/([^']+)'/g, (m, k, f) => `${k} '${pathToFileURL(path.join(B.APP, f)).href}'`) + '\nexport { settle, afterOpenings };';
  fs.writeFileSync(path.join(process.argv[3], '_ops17s.mjs'), src);
}
const P = await import(pathToFileURL(path.resolve(process.argv[3], '_ops17s.mjs')).href);
const text = new TextDecoder();
const out = process.argv[2]; fs.mkdirSync(out, { recursive: true });
const SEG = (a, b, t) => ({ a, b, ...(t ? { typeKey: t } : {}) });
const bld = async (name, f) => {
  const src = N.newBuilding({ name, levels: N.stackLevels(3, 3000, (i) => 'Level ' + (i + 1)), fileName: 'r.ifc', now: new Date('2026-12-13T12:00:00Z') });
  const ed = await load(src);
  const w0 = new ModelWriter(B.WebIFC, ed.api, ed.mid);
  const levels = LV.readLevels(w0);
  const mc = (o) => quiet(() => ed.modelChange(o, { label: 'x', verb: 'x' }));
  f(mc, levels.map((l) => l.guid));
  return text.decode(ed.save());
};
const bases = {};
bases.rooms = await bld('Rooms', (mc, g) => {
  mc(OPS.drawWalls({ storey: g[0], segs: [SEG([0, 0], [6000, 0]), SEG([6000, 0], [6000, 4000]), SEG([6000, 4000], [0, 4000]), SEG([0, 4000], [0, 0]), SEG([3000, 0], [3000, 4000], 'int-2x4')], typeKey: 'ext-2x6' }));
  mc(OPS.drawWalls({ storey: g[1], segs: [SEG([0, 0], [4000, 0]), SEG([4000, 0], [4000, 3000]), SEG([4000, 3000], [0, 3000]), SEG([0, 3000], [0, 0])], typeKey: 'cmu-8', height: 2800 }));
  mc(OPS.placeFloor({ storey: g[0], seed: [1500, 2000], mode: 'room', kind: 'wood' }));
  mc(OPS.placeFloor({ storey: g[0], seed: [4500, 2000], mode: 'room', kind: 'concrete' }));
  mc(OPS.placeFloor({ storey: g[1], seed: [2000, 1500], mode: 'building', kind: 'wood' }));
  mc(OPS.placeCeiling({ storey: g[0], seed: [1500, 2000], mode: 'room', height: 2400 }));
  mc(OPS.placeCeiling({ storey: g[0], seed: [4500, 2000], mode: 'building', height: 2800 }));
  mc(OPS.placeCeiling({ storey: g[0], seed: [4500, 2000], mode: 'outline', height: 2600, points: [[3200, 200], [5800, 200], [5800, 3800], [3200, 3800]] }));
});
// a room split by a separator (a line with no thickness) and a curved wall that a partition ends on a hair inside
bases.sep = await bld('Sep', (mc, g) => {
  mc(OPS.drawWalls({ storey: g[0], segs: [SEG([0, 0], [6000, 0]), SEG([6000, 0], [6000, 4000]), SEG([6000, 4000], [0, 4000]), SEG([0, 4000], [0, 0])], typeKey: 'ext-2x6' }));
  quiet(() => { const ed = null; });
});
{ // the separator is written with the model's own writer
  const ed = await load(bases.sep), w = new ModelWriter(B.WebIFC, ed.api, ed.mid);
  const lv = LV.readLevels(w);
  quiet(() => w.run((w) => { RB.addBound(w, { storey: lv[0].id, kind: 'room', a: [3000, 0], b: [3000, 4000] }); MS.syncDerived(w, lv[0].id); }));
  bases.sep = text.decode(ed.save());
}
bases.curved = await bld('Curved', (mc, g) => {
  mc(OPS.drawWalls({ storey: g[0], segs: [SEG([0, 0], [6000, 0]), SEG([6000, 0], [6000, 4000]), SEG([6000, 4000], [0, 4000]), SEG([0, 4000], [0, 0])], typeKey: 'ext-2x6' }));
  mc(OPS.drawWalls({ storey: g[1], segs: [{ a: [0, 0], b: [4000, 0], bulge: 0.5 }, { a: [4000, 0], b: [0, 0], bulge: 0.5 }], typeKey: 'ext-2x6' }));
  mc(OPS.drawWalls({ storey: g[2], segs: [{ a: [0, 0], b: [4000, 0], bulge: 0.5 }, { a: [4000, 0], b: [0, 0], bulge: 0.5 }, SEG([2000, 0], [2000, 1000], 'int-2x4')], typeKey: 'ext-2x6' }));
});
// a house: four walls, a floor, a ceiling and a pitched roof over them
bases.roofed = await bld('Roofed', (mc, g) => {
  mc(OPS.drawWalls({ storey: g[0], segs: [SEG([0, 0], [6000, 0]), SEG([6000, 0], [6000, 4000]), SEG([6000, 4000], [0, 4000]), SEG([0, 4000], [0, 0])], typeKey: 'ext-2x6' }));
  mc(OPS.placeFloor({ storey: g[0], seed: [3000, 2000], mode: 'room', kind: 'wood' }));
  mc(OPS.placeCeiling({ storey: g[0], seed: [3000, 2000], mode: 'room', height: 2700 }));
  mc(OPS.placeRoof({ storey: g[0], seed: [3000, 2000], pitch: 30, overhang: 300, gables: [] }));
});
const info = {};
for (const [k, t] of Object.entries(bases)) {
  const ed = await load(t), w = new ModelWriter(B.WebIFC, ed.api, ed.mid);
  const D = MS.readDerived(w);
  info[k] = { roofs: D.roofs.map((x) => x.guid), text: t, walls: MW.readWalls(w).map((x) => x.guid), levels: LV.readLevels(w).map((l) => ({ id: l.id, guid: l.guid })),
    floors: D.floors.map((x) => x.guid), ceilings: D.ceilings.map((x) => x.guid), spaces: D.spaces.map((x) => x.guid) };
}
const keyErr = (key) => Object.assign(new Error(key), { key });
const decode = (c) => { const o = { ...c }; for (const k of ['baseOffset', 'topOffset', 'height', 'bulge']) if (k in o) o[k] = c[k] === null ? NaN : c[k]; return o; };
const loopsOf = (w, st) => MS.storeyLoops(w, st);
const run = (w, s, i) => {
  const g = (x) => (typeof x === 'number' ? i.walls[x] : x), st = (x) => i.levels[x].id;
  switch (s.fn) {
    case 'settle': P.settle(w, s.storeys.map(st), s.force ? s.force.map(g) : null); return null;
    case 'regenAll': return OPS.regenAll(w);
    case 'changeWall': {
      const before = MW.readWalls(w), guid = g(s.wall), wall = before.find((x) => x.guid === guid);
      if (!wall) throw keyErr('model.err.nowall');
      const changes = decode(s.changes), ops0 = OPN.readOpenings(w, null, before);
      const r = MW.updateWall(w, guid, changes, s.opts || {});
      if (changes.a || changes.b || changes.typeKey || changes.justification || changes.extSide || changes.taper !== undefined) {
        const after = MW.readWalls(w), done = new Map(r.guids.map((x) => [x, after.find((y) => y.guid === x)]).filter(([, y]) => y).map(([x, y]) => [x, { a: y.a, b: y.b }]));
        const more = WT.holdPlan(w, before, done, [guid]);
        for (const [gg, m] of more) if (!done.has(gg)) { MW.updateWall(w, gg, { a: m.a, b: m.b }, { carryJoined: false }); r.guids.push(gg); }
      }
      P.afterWallMove(w, before, ops0, r.guids, !!changes.typeKey || changes.taper !== undefined);
      P.settle(w, [wall.storey], r.guids);
      return { id: w.byGuid(guid) };
    }
    case 'removeWalls': { const r = MW.deleteWalls(w, s.walls.map(g)); P.settle(w, r.storeys); return null; }
    case 'replaceWalls': {   // walls taken away and others drawn in ONE settle (a room drawn again over where one stood)
      const r = MW.deleteWalls(w, s.del.map(g)); const storeys = new Set(r.storeys);
      for (const x of s.segs) { MW.addWall(w, { storey: st(s.storey), a: x.a, b: x.b, typeKey: x.typeKey || 'ext-2x6', guid: x.guid }); storeys.add(st(s.storey)); }
      P.settle(w, [...storeys]); return null;
    }
    case 'drawWalls': {
      const stId = st(s.storey), made = [];
      for (const x of s.segs) { const r = MW.addWall(w, { storey: stId, a: x.a, b: x.b, typeKey: x.typeKey || 'ext-2x6', guid: x.guid }); made.push(r.id); }
      P.settle(w, [stId]);
      return { ids: made };
    }
    case 'placeFloor': { const r = MS.addFloor(w, { storey: st(s.storey), seed: s.seed, mode: s.mode, kind: s.kind, guid: s.guid }); MS.syncDerived(w, st(s.storey)); return { id: r.id }; }
    case 'placeCeiling': { const r = MS.addCeiling(w, { storey: st(s.storey), seed: s.seed, mode: s.mode, height: s.height, thickness: s.thickness, guid: s.guid }); MS.syncDerived(w, st(s.storey)); return { id: r.id }; }
    case 'changeDerived': {
      const guid = i[s.list][s.idx]; const r = MS.updateDerived(w, guid, s.changes);
      if (r.storey !== null) MS.syncDerived(w, r.storey);
      return { kind: r.kind, storey: r.storey };
    }
    case 'removeDerived': {
      const guids = s.refs.map(([l, k]) => i[l][k]); const sts = MS.deleteDerived(w, guids);
      P.settle(w, [...sts]); return { storeys: [...sts] };
    }
    case 'hold': {   // the room's floor or ceiling let go of its room (MW.686)
      const guid = i[s.list][s.idx], D = MS.readDerived(w), x = [...D.floors, ...D.ceilings].find((y) => y.guid === guid);
      const L = loopsOf(w, x.storey), loop = MR.loopAt(L.rooms, x.seed);
      MS.holdSurface(w, s.list === 'ceilings' ? 'ceiling' : 'floor', x.id, loop); return null;
    }
    case 'syncOne': return MS.syncDerived(w, st(s.storey));
    case 'read': {
      const D = MS.readDerived(w);
      return { spaces: D.spaces.map((x) => ({ n: x.number, name: x.name, seed: x.seed, bounds: x.bounds, fl: x.floorLink, cl: x.ceilingLink })),
        floors: D.floors.map((x) => ({ mode: x.mode, seed: x.seed, held: !!x.held })), ceilings: D.ceilings.map((x) => ({ mode: x.mode, seed: x.seed, held: !!x.held, h: x.height })) };
    }
    case 'loops': {
      const L = loopsOf(w, st(s.storey)), r4 = (p) => p.map((q) => [Math.round(q[0] * 1e4) / 1e4, Math.round(q[1] * 1e4) / 1e4]);
      return { rooms: L.rooms.map((r) => ({ poly: r4(r.poly), holes: r.holes.map(r4), area: r.area, perimeter: r.perimeter })), outlines: L.outlines.map((o) => ({ poly: r4(o.poly), area: o.area })),
        walls: L.walls.map((x) => x.guid), polys: [...L.wallPolys].map(([k, p]) => [k, r4(p)]) };
    }
    default: throw new Error('unknown step ' + s.fn);
  }
};
let seed = 1;
const mul = () => { seed = (seed + 0x6D2B79F5) | 0; const a = seed; let t = Math.imul(a ^ (a >>> 15), 1 | a); t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t; return (t ^ (t >>> 14)) >>> 0; };
Object.defineProperty(globalThis, 'crypto', { configurable: true, value: { getRandomValues: (b) => { for (let k = 0; k < b.length; k++) b[k] = mul() & 255; return b; } } });
const scenarios = [];
const sc = async (name, base, steps) => {
  const i = info[base];
  const o = await B.runOp(name, i.text, (w) => {
    seed = 1;
    const results = [];
    for (const s of steps) { try { results.push({ ok: clean(run(w, s, i)) ?? null }); } catch (e) { results.push({ threw: String(e.message) }); } }
    return { results };
  });
  scenarios.push({ name, base, steps, op: o });
};
const R = { fn: 'read' }, LP = (storey) => ({ fn: 'loops', storey });
const upd = (wall, changes) => ({ fn: 'changeWall', wall, changes });
// rooms: 0..3 the outer walls of level 1 (0 (0,0)-(6000,0), 1 right, 2 top, 3 left), 4 the partition x = 3000; 5..8 the walls of level 2
await sc('rooms-read', 'rooms', [R, LP(0), LP(1)]);
await sc('rooms-settle', 'rooms', [{ fn: 'settle', storeys: [0] }, { fn: 'settle', storeys: [0, 1] }, { fn: 'settle', storeys: [1, 0], force: [0, 5] }, R]);
await sc('rooms-regen-all', 'rooms', [{ fn: 'regenAll' }, R]);
await sc('rooms-move-partition', 'rooms', [upd(4, { a: [2000, 0], b: [2000, 4000] }), R, LP(0)]);
await sc('rooms-move-partition-twice', 'rooms', [upd(4, { a: [4000, 0], b: [4000, 4000] }), upd(4, { a: [3500, 0], b: [3500, 4000] }), R]);
await sc('rooms-move-corner', 'rooms', [upd(1, { a: [7000, 0], b: [7000, 4000] }), R]);
await sc('rooms-shrink', 'rooms', [upd(2, { a: [6000, 3000], b: [0, 3000] }), R, LP(0)]);
await sc('rooms-open-partition', 'rooms', [upd(4, { b: [3000, 2000] }), R, LP(0)]);
await sc('rooms-remove-partition', 'rooms', [{ fn: 'removeWalls', walls: [4] }, R]);
await sc('rooms-remove-outer', 'rooms', [{ fn: 'removeWalls', walls: [3] }, R, LP(0)]);
await sc('rooms-remove-then-redraw', 'rooms', [{ fn: 'replaceWalls', storey: 0, del: [3], segs: [{ a: [0, 4000], b: [0, 0], guid: '0SpaceOra0000000000001' }] }, R]);
await sc('rooms-replace-room', 'rooms', [{ fn: 'replaceWalls', storey: 0, del: [0, 1, 2, 3, 4], segs: [{ a: [100, 100], b: [5900, 100], guid: '0SpaceOra0000000000001' }, { a: [5900, 100], b: [5900, 3900], guid: '0SpaceOra0000000000002' }, { a: [5900, 3900], b: [100, 3900], guid: '0SpaceOra0000000000003' }, { a: [100, 3900], b: [100, 100], guid: '0SpaceOra0000000000004' }] }, R]);
await sc('rooms-draw-partition', 'rooms', [{ fn: 'drawWalls', storey: 0, segs: [{ a: [0, 2000], b: [3000, 2000], typeKey: 'int-2x4', guid: '0SpaceOra0000000000005' }] }, R]);
await sc('rooms-draw-new-room', 'rooms', [{ fn: 'drawWalls', storey: 1, segs: [{ a: [1000, 0], b: [1000, 3000], typeKey: 'int-2x4', guid: '0SpaceOra0000000000006' }] }, R]);
await sc('rooms-ceiling-height', 'rooms', [{ fn: 'changeDerived', list: 'ceilings', idx: 0, changes: { height: 2200 } }, R, { fn: 'changeDerived', list: 'ceilings', idx: 0, changes: { height: 5000 } }, R]);
await sc('rooms-ceiling-outline-height', 'rooms', [{ fn: 'changeDerived', list: 'ceilings', idx: 2, changes: { height: 2000 } }, R]);
await sc('rooms-floor-thickness', 'rooms', [{ fn: 'changeDerived', list: 'floors', idx: 0, changes: { thickness: 300, offset: 20 } }, R]);
await sc('rooms-space-name', 'rooms', [{ fn: 'changeDerived', list: 'spaces', idx: 0, changes: { name: 'Kitchen', number: '110' } }, R]);
await sc('rooms-remove-ceiling', 'rooms', [{ fn: 'removeDerived', refs: [['ceilings', 0]] }, R]);
await sc('rooms-remove-floor', 'rooms', [{ fn: 'removeDerived', refs: [['floors', 0]] }, R]);
await sc('rooms-remove-all-derived', 'rooms', [{ fn: 'removeDerived', refs: [['ceilings', 0], ['ceilings', 1], ['ceilings', 2], ['floors', 0], ['floors', 1], ['spaces', 0]] }, R]);
await sc('rooms-add-floor', 'rooms', [{ fn: 'placeFloor', storey: 1, seed: [2000, 1500], mode: 'room', kind: 'concrete', guid: '0SpaceOra0000000000007' }, R]);
await sc('rooms-add-floor-noroom', 'rooms', [{ fn: 'placeFloor', storey: 1, seed: [9000, 9000], mode: 'room', kind: 'wood', guid: '0SpaceOra0000000000008' }]);
await sc('rooms-add-ceiling', 'rooms', [{ fn: 'placeCeiling', storey: 1, seed: [2000, 1500], mode: 'room', height: 2300, thickness: 20, guid: '0SpaceOra0000000000009' }, R]);
await sc('rooms-add-ceiling-low', 'rooms', [{ fn: 'placeCeiling', storey: 0, seed: [4500, 2000], mode: 'room', height: 2100, guid: '0SpaceOra0000000000010' }, R]);
await sc('rooms-hold-floor', 'rooms', [{ fn: 'hold', list: 'floors', idx: 0 }, upd(4, { a: [2000, 0], b: [2000, 4000] }), R]);
await sc('rooms-hold-ceiling', 'rooms', [{ fn: 'hold', list: 'ceilings', idx: 0 }, upd(4, { a: [2000, 0], b: [2000, 4000] }), R]);
await sc('rooms-hold-then-redraw', 'rooms', [{ fn: 'hold', list: 'floors', idx: 0 }, { fn: 'removeWalls', walls: [3] }, R]);
await sc('rooms-pinned-none', 'rooms', [{ fn: 'syncOne', storey: 0 }, { fn: 'syncOne', storey: 1 }, { fn: 'syncOne', storey: 2 }]);
await sc('sep-read', 'sep', [R, LP(0)]);
await sc('sep-settle', 'sep', [{ fn: 'settle', storeys: [0] }, R]);
await sc('sep-move-wall', 'sep', [upd(1, { a: [7000, 0], b: [7000, 4000] }), R]);
await sc('sep-draw-partition', 'sep', [{ fn: 'drawWalls', storey: 0, segs: [{ a: [0, 2000], b: [3000, 2000], typeKey: 'int-2x4', guid: '0SpaceOra0000000000011' }] }, R, LP(0)]);
await sc('curved-read', 'curved', [R, LP(0), LP(1), LP(2)]);
await sc('curved-settle', 'curved', [{ fn: 'settle', storeys: [0, 1, 2] }, R]);
await sc('curved-move', 'curved', [upd(5, { a: [0, 0], b: [4500, 0] }), R, LP(1)]);
await sc('curved-partition-ends', 'curved', [{ fn: 'drawWalls', storey: 1, segs: [{ a: [2000, 0], b: [2000, 1700], typeKey: 'int-2x4', guid: '0SpaceOra0000000000012' }] }, R, LP(1)]);
await sc('curved-partition-radial', 'curved', [{ fn: 'drawWalls', storey: 2, segs: [{ a: [2000, 100], b: [2000, 1000], typeKey: 'int-2x4', guid: '0SpaceOra0000000000013' }] }, R, LP(2)]);
// a partition that ends exactly on the axes of two curved walls: its end is cut on the wall's true circle, the outline is a polygon of chords (FX.1107)
{
  const g1 = ARC.wallGeom({ a: [0, 0], b: [4000, 0], bulge: 0.5 }), g2 = ARC.wallGeom({ a: [4000, 0], b: [0, 0], bulge: 0.5 });
  const p1 = g1.at(g1.L / 2, 0), p2 = g2.at(g2.L / 2, 0);
  await sc('curved-weld', 'curved', [{ fn: 'drawWalls', storey: 1, segs: [{ a: p1, b: p2, typeKey: 'int-2x4', guid: '0SpaceOra0000000000014' }] }, R, LP(1)]);
  await sc('curved-weld-end-only', 'curved', [{ fn: 'drawWalls', storey: 1, segs: [{ a: p1, b: [p1[0], p1[1] / 2], typeKey: 'int-2x4', guid: '0SpaceOra0000000000015' }] }, R, LP(1)]);
  for (let k = 1; k <= 6; k += 2) { const t = (k / 7) * g1.L, q1 = g1.at(t, 0); await sc('curved-weld-radial-' + k, 'curved', [{ fn: 'drawWalls', storey: 1, segs: [{ a: q1, b: [q1[0], -q1[1]], typeKey: 'int-2x4', guid: '0SpaceOra00000000000' + (20 + k) }] }, R, LP(1)]); }
}
fs.writeFileSync(path.join(out, 'space_sync_bases_oracle.json'), JSON.stringify({ info }));
await sc('roofed-read', 'roofed', [R, { fn: 'settle', storeys: [0] }, { fn: 'regenAll' }]);
await sc('roofed-move-wall', 'roofed', [upd(1, { a: [7000, 0], b: [7000, 4000] }), R]);
await sc('roofed-raise-wall', 'roofed', [upd(0, { height: 3400 }), R]);
await sc('roofed-roof-pitch', 'roofed', [{ fn: 'changeDerived', list: 'roofs', idx: 0, changes: { pitch: 40 } }, R]);
await sc('roofed-roof-overhang', 'roofed', [{ fn: 'changeDerived', list: 'roofs', idx: 0, changes: { overhang: 500, thickness: 150 } }, R]);
await sc('roofed-roof-gables', 'roofed', [{ fn: 'changeDerived', list: 'roofs', idx: 0, changes: { gables: [0, 2] } }, R]);
await sc('roofed-remove-roof', 'roofed', [{ fn: 'removeDerived', refs: [['roofs', 0]] }, R]);
const groups = { space_sync_walls_oracle: /^rooms-(read|settle|regen|move|shrink|open|remove-(partition|outer)|replace|draw)/, space_sync_derived_oracle: /^rooms-(ceiling|floor|space|remove-(ceiling|floor|all)|add|hold|pinned|remove-then)/, space_sync_sep_oracle: /^(sep|curved)-/, space_sync_roof_oracle: /^roofed-/ };
for (const [f, re] of Object.entries(groups)) { fs.writeFileSync(path.join(out, f + '.json'), JSON.stringify({ scenarios: scenarios.filter((n) => re.test(n.name)) })); console.log(f, fs.statSync(path.join(out, f + '.json')).size, scenarios.filter((n) => re.test(n.name)).length); }
console.log('scenarios', scenarios.length, 'bases', fs.statSync(path.join(out, 'space_sync_bases_oracle.json')).size);
console.log('threw', scenarios.filter((n) => n.op.threw).map((n) => n.name + ':' + n.op.threw).join(' | '));
