// The Node oracle for wall-shape.js (BimCraft 0.17.0) beyond the body writer: wall openings (putOpening, addWallOpening, changeWallOpening,
// removeWallOpenings, openingToElement, elementsToOpenings, heads, reveals, lintels), the Shape op (setWallShape, setWallsShape, setWallShapeIn),
// the base on the ground (groundBottom, setWallBaseOnGround), copyShape, and the hook afterMove. Each scenario runs its steps in ONE change on a copy
// of a base model of tests/data/wall_write_bases_oracle.json (made by tests/wall_write_bases.mjs) and records what each step returned or threw and
// every line that changed. The steps are the bodies of the JavaScript ops WITHOUT the follow-ups op() runs after them (wall-shape.js is loaded with
// `op` replaced by a plain call; the follow-ups are other slices' or not ported).
//   node tests/wall_openings_oracle.mjs <out-dir> <scratch-dir> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs'; import { pathToFileURL } from 'node:url';
import { boot, clean, quiet } from './wall_e_common.mjs';
const B = await boot(process.argv[4]);
const { imp, load, ModelWriter } = B;
const MW = await imp('model-walls.js'), OPN = await imp('model-openings.js'), WT = await imp('wall-tools.js'), { val } = await imp('ifc-util.js');
const rewrite = (file, extra, swapOp) => {
  let src = fs.readFileSync(path.join(B.APP, file), 'utf8');
  if (swapOp) src = src.replace("import { op } from './model-ops.js';", 'const op = (fn) => (w) => fn(w);');
  src = src.replace(/(from|import) '\.\/([^']+)'/g, (m, k, f) => `${k} '${pathToFileURL(path.join(B.APP, f)).href}'`) + '\n' + extra + '\n';
  const out = path.join(process.argv[3], '_' + file.replace('.js', '') + '17.mjs'); fs.writeFileSync(out, src);
  return import(pathToFileURL(out).href);
};
const WS = await rewrite('wall-shape.js', 'export { applyShape, copyShape, writeOpeningBody, checkOpening, applyOnGround, writeShaped, followThickness, afterMove };', true);
const OPS = await rewrite('model-ops.js', 'export { settle, afterOpenings };', false);
const bases = JSON.parse(fs.readFileSync(path.join(path.dirname(new URL(import.meta.url).pathname), 'data/wall_write_bases_oracle.json'), 'utf8')).info;
const out = process.argv[2]; fs.mkdirSync(out, { recursive: true });
const END = 'ENDSEC;\nEND-ISO';
const pin = (text, id) => text.replace(END, `#90000=IFCPROPERTYSINGLEVALUE('Pinned',$,IFCBOOLEAN(.T.),$);\n#90001=IFCPROPERTYSET('0Pin0000000000000001',$,'CadCraft_Pin',$,(#90000));\n#90002=IFCRELDEFINESBYPROPERTIES('0Pin0000000000000002',$,$,$,(#${id}),#90001);\n` + END);
const keyErr = (key) => Object.assign(new Error(key), { key });
const nan = (v) => (v === null || v === undefined ? NaN : v);
const decodeHead = (h) => (h ? { ...h, ...(h.pts ? {} : {}) } : h);
const spec = (s) => { const o = { ...s }; for (const k of ['offset', 'width', 'height', 'sill']) if (k in o) o[k] = nan(o[k]); if (o.head) o.head = decodeHead(o.head); return o; };

// fixed GlobalIds for the openings the steps make (the JavaScript hands out random ones)
const run = (w, s, i, ctx) => {
  const g = (x) => (typeof x === 'number' ? i.walls[x] : x);
  const open = (x) => (x && typeof x === 'object' && 'open' in x ? ctx.made[x.open] : x);
  const walls = () => MW.readWalls(w);
  switch (s.fn) {
    case 'add': {
      const sp = spec(s.spec); const r = WS.addWallOpening({ ...sp, wall: g(s.wall) })(w);
      const guid = [...r.made.keys()][0]; ctx.made.push(guid);
      return { id: r.id, ids: r.ids, made: [...r.made.values()] };
    }
    case 'change': { const r = WS.changeWallOpening(open(s.open), spec(s.ch))(w); return { id: r.id, ids: r.ids }; }
    case 'remove': { const r = WS.removeWallOpenings(s.opens.map(open))(w); return { id: r.id, ids: r.ids }; }
    case 'read': return WS.readWallOpenings(w).map((o) => ({ id: o.id, wall: o.wall, offset: o.offset, width: o.width, height: o.height, sill: o.sill, head: o.head, reveal: o.reveal, lintel: o.lintel ? { ...o.lintel, guid: o.lintel.guid ? '<g>' : '' } : null, through: o.through }));
    case 'toElement': { const r = WS.openingToElement(open(s.open), s.kind)(w); return { id: r.id, ids: r.ids, made: [...r.made.values()] }; }
    case 'toOpenings': { const r = WS.elementsToOpenings(s.guids.map((x) => (typeof x === 'object' ? ctx.elem[x.elem] : x)))(w); return { id: r.id, ids: r.ids, made: [...r.made.values()] }; }
    case 'elems': { const l = OPN.readOpenings(w, null, walls()); ctx.elem = l.map((o) => o.guid); return l.map((o) => o.id); }
    case 'shape': { const r = WS.setWallShape(g(s.wall), s.ch)(w); return { id: r.id, ids: r.ids }; }
    case 'shapes': { const r = WS.setWallsShape(s.walls.map(g), s.ch)(w); return { id: r.id, ids: r.ids }; }
    case 'shapeIn': { const wall = walls().find((x) => x.guid === g(s.wall)); WS.setWallShapeIn(w, wall, s.ch); MW.regenWalls(w, wall.storey, [wall.guid]); return null; }
    case 'regen': return MW.regenWalls(w, i.levels[s.storey].id, s.force ? s.force.map(g) : undefined);
    case 'update': { const r = MW.updateWall(w, g(s.wall), s.changes, s.opts || {}); return { guids: r.guids }; }
    case 'readGround': { const wall = walls().find((x) => x.guid === g(s.wall)); return WS.readBaseOnGround(w, wall); }
    case 'ground': { const r = WS.setWallBaseOnGround(g(s.wall), s.args || {})(w); return { id: r.id, ids: r.ids }; }
    case 'groundBottom': {
      const wall = walls().find((x) => x.guid === g(s.wall)), f = s.f;
      const fn = (x, y) => { const z = f.kind === 'slope' ? f.z0 + f.kx * x + f.ky * y : f.kind === 'steps' ? f.z0 + Math.floor(x / f.step) * f.rise : f.kind === 'hole' ? (x > f.from && x < f.to ? null : f.z0 + f.kx * x) : null; return z; };
      return WS.groundBottom(wall, fn, s.step);
    }
    case 'copy': {
      const before = walls(), src = before.find((x) => x.guid === g(s.src)), ops = WS.readWallOpenings(w, before);
      const fresh = (key) => '0CopyShape' + String(10000000000 + key.length * 7 + (ctx.seq++)).slice(1, 11);
      return { wrote: WS.copyShape(w, src, g(s.dst), { guidFor: fresh, attach: s.attach ? () => '' : (x) => x, openings: ops }) };
    }
    case 'move': {
      const before = walls(), guid = g(s.wall), ops0 = OPN.readOpenings(w, null, before);
      const r = MW.updateWall(w, guid, s.changes, s.opts || {});
      OPS.afterWallMove(w, before, ops0, r.guids, false);
      return { guids: r.guids };
    }
    default: throw new Error('unknown step ' + s.fn);
  }
};

const scenarios = [];
const sc = async (name, base, steps, { pinWall = null } = {}) => {
  const i = bases[base]; const text = pinWall !== null ? pin(i.text, i.wallIds[pinWall]) : i.text;
  const ctx = { made: [], elem: [], seq: 0 };
  const o = await B.runOp(name, text, (w) => {
    const results = [];
    for (const s of steps) { try { results.push({ ok: clean(run(w, s, i, ctx)) ?? null }); } catch (e) { results.push({ threw: String(e.message) }); } }
    return { results };
  });
  scenarios.push({ name, base, pinWall, steps, op: o });
};
const A = (wall, o, extra) => ({ fn: 'add', wall, spec: o, ...(extra || {}) });
const ok = { offset: 1000, width: 900, height: 1200, sill: 900 };
await sc('add-basic', 'open', [A(0, ok), A(0, { offset: 3000, width: 1000, height: 2100, sill: 0 }), { fn: 'read' }]);
await sc('add-no-sill', 'open', [A(0, { offset: 500, width: 800, height: 900 }), A(1, { offset: 500, width: 800, height: 900 })]);
await sc('add-room', 'room', [A(0, ok), A(2, ok), { fn: 'read' }]);
await sc('add-errors', 'open', [A('nope', ok), A(0, { ...ok, width: 40 }), A(0, { ...ok, height: 49 }), A(0, { ...ok, offset: -5 }), A(0, { ...ok, offset: 5200 }), A(0, { ...ok, sill: -50 }),
  A(0, { ...ok, sill: 2500 }), A(0, { offset: null, width: 900, height: 1200 }), A(0, { ...ok, width: null }), A(0, { ...ok, sill: 1e9 }), A(0, { ...ok, offset: -0.4 }), A(0, { ...ok, offset: 5100.4 })]);
await sc('add-heads', 'open', [
  A(0, { ...ok, head: { kind: 'arch', rise: 300 } }), A(0, { ...ok, offset: 2200, head: { kind: 'halfround' }, height: 1200 }), A(0, { offset: 3500, width: 600, height: 1200, sill: 900, head: { kind: 'rounded', radius: 200 } }),
  A(0, { offset: 4400, width: 600, height: 600, sill: 900, head: { kind: 'circle' } }), A(0, { offset: 100, width: 700, height: 900, sill: 900, head: { kind: 'flat' } }),
  A(0, { offset: 800, width: 800, height: 1000, sill: 500, head: { kind: 'outline', pts: [[0, 0, 0], [800, 0, 0], [800, 700, 0], [400, 1000, 0], [0, 700, 0]] } }), { fn: 'read' }]);
await sc('add-head-errors', 'open', [
  A(0, { ...ok, head: { kind: 'arch', rise: 5 } }), A(0, { ...ok, head: { kind: 'arch', rise: 500 } }), A(0, { ...ok, width: 900, height: 300, head: { kind: 'arch', rise: 400 } }),
  A(0, { ...ok, width: 1200, height: 500, head: { kind: 'halfround' } }), A(0, { ...ok, head: { kind: 'rounded', radius: 5 } }), A(0, { ...ok, head: { kind: 'rounded', radius: 600 } }),
  A(0, { ...ok, head: { kind: 'circle' } }), A(0, { ...ok, head: { kind: 'bogus' } }), A(0, { ...ok, head: { kind: 'arch' } })]);
const rev = { finish: 'plaster', depth: 40 }, lin = { height: 200, bearing: 150, material: 'concrete' };
await sc('add-reveal-lintel', 'open', [A(0, { ...ok, reveal: rev }), A(0, { ...ok, offset: 2500, lintel: lin }), A(0, { ...ok, offset: 4000, width: 700, head: { kind: 'arch', rise: 200 }, reveal: { finish: 'wood' }, lintel: { ...lin, material: '' } }), { fn: 'read' }]);
await sc('add-reveal-lintel-errors', 'open', [
  A(0, { ...ok, reveal: { finish: 'x', depth: 0 } }), A(0, { ...ok, reveal: { finish: 'x', depth: 400 } }), A(0, { ...ok, reveal: { finish: 'x', depth: 140 } }), A(0, { ...ok, reveal: { finish: 'x', depth: 139.9 } }),
  A(0, { ...ok, lintel: { height: 10, bearing: 100 } }), A(0, { ...ok, lintel: { height: 200, bearing: -1 } }), A(0, { ...ok, lintel: { height: 200 } }),
  A(0, { ...ok, offset: 100, lintel: lin }), A(0, { ...ok, offset: 4500, lintel: lin }), A(0, { ...ok, sill: 1500, lintel: lin }),
  A(0, { offset: 1000, width: 600, height: 600, sill: 900, head: { kind: 'circle' }, lintel: lin })]);
await sc('add-curved', 'open', [A(5, { offset: 500, width: 800, height: 1000, sill: 600 }), A(5, { offset: 2000, width: 800, height: 1000, sill: 600, head: { kind: 'arch', rise: 250 } }), A(5, { ...ok, lintel: lin }), A(5, { offset: 1200, width: 500, height: 500, sill: 800, head: { kind: 'circle' } }), { fn: 'read' }]);
await sc('add-ab', 'ab', [A(0, { offset: 3500, width: 800, height: 900, sill: 900 }), A(1, { offset: 500, width: 800, height: 900, sill: 900 }), A(0, { offset: 100, width: 800, height: 900, sill: 900, lintel: lin })]);
const C = (open, ch) => ({ fn: 'change', open: { open }, ch });
await sc('change-basic', 'open', [A(0, ok), C(0, { offset: 1500 }), C(0, { width: 1100, height: 1300 }), C(0, { sill: 600 }), C(0, { offset: 1500, width: 700, height: 800, sill: 1000 }), { fn: 'read' }]);
await sc('change-errors', 'open', [A(0, ok), C(0, { width: 30 }), C(0, { offset: 9000 }), C(0, { sill: 2800 }), { fn: 'change', open: 'nope', ch: { offset: 5 } }, C(0, { offset: null, width: null }), C(0, {})]);
await sc('change-head', 'open', [A(0, ok), C(0, { head: { kind: 'arch', rise: 300 } }), C(0, { head: { kind: 'halfround' } }), C(0, { head: null }), C(0, { head: { kind: 'rounded', radius: 100 } }), C(0, { head: { kind: 'flat' } }), { fn: 'read' }]);
await sc('change-circle', 'open', [A(0, { ...ok, lintel: lin }), C(0, { head: { kind: 'circle' } }), { fn: 'read' }, C(0, { head: { kind: 'circle', dia: 500 } }), C(0, { width: 700 }), C(0, { height: 800 }), C(0, { head: { kind: 'circle' }, lintel: lin }), C(0, { head: null, lintel: null }), { fn: 'read' }]);
await sc('change-extras', 'open', [A(0, { ...ok, reveal: rev, lintel: lin }), C(0, { reveal: null }), { fn: 'read' }, C(0, { lintel: null }), { fn: 'read' }, C(0, { lintel: { ...lin, height: 300 }, reveal: { finish: 'tile', depth: 30 } }), C(0, { lintel: { ...lin, bearing: 5000 } }), { fn: 'read' }]);
await sc('change-curved', 'open', [A(5, { offset: 500, width: 800, height: 1000, sill: 600 }), C(0, { offset: 900 }), C(0, { head: { kind: 'arch', rise: 200 } }), { fn: 'read' }]);
await sc('remove', 'open', [A(0, ok), A(0, { ...ok, offset: 2500, lintel: lin }), A(1, ok), { fn: 'remove', opens: [{ open: 0 }] }, { fn: 'read' }, { fn: 'remove', opens: [{ open: 1 }, { open: 2 }, 'nope'] }, { fn: 'read' }, { fn: 'remove', opens: [] }, { fn: 'remove', opens: ['nope'] }]);
await sc('to-element', 'open', [A(0, ok), { fn: 'toElement', open: { open: 0 }, kind: 'door' }, A(0, { ...ok, offset: 3000 }), { fn: 'toElement', open: { open: 1 }, kind: 'window' }, { fn: 'toElement', open: 'nope', kind: 'door' }, { fn: 'read' }]);
await sc('to-element-lintel', 'open', [A(0, { ...ok, lintel: lin, head: { kind: 'arch', rise: 200 }, reveal: rev }), { fn: 'toElement', open: { open: 0 }, kind: 'door' }]);
await sc('to-openings', 'ab', [{ fn: 'elems' }, { fn: 'toOpenings', guids: [{ elem: 0 }] }, { fn: 'read' }, { fn: 'toOpenings', guids: ['nope'] }]);
await sc('to-openings-both', 'ab', [{ fn: 'elems' }, { fn: 'toOpenings', guids: [{ elem: 0 }, { elem: 1 }] }, { fn: 'read' }]);
await sc('to-openings-round', 'ab', [A(0, { offset: 3600, width: 900, height: 1200, sill: 900 }), { fn: 'toElement', open: { open: 0 }, kind: 'window' }, { fn: 'elems' }, { fn: 'toOpenings', guids: [{ elem: 0 }, { elem: 1 }, { elem: 2 }] }, { fn: 'read' }]);

const S = (wall, ch) => ({ fn: 'shape', wall, ch });
await sc('shape-profile', 'open', [S(0, { profile: { top: [[0, 2000], [3000, 2800], [6000, 2000]] } }), S(0, { profile: { bottom: [[0, 0], [6000, 200]] } }), S(0, { profile: null }), { fn: 'regen', storey: 0 }]);
await sc('shape-profile-errors', 'open', [S(0, { profile: { top: [[0, 2000]] } }), S(0, { profile: { top: [[0, 2000], [0, 2500]] } }), S(0, { profile: { top: [[0, 2000], [9000, 2500]] } }), S(0, { profile: { top: [[0, 2000], [6000, null]] } }), S(0, { profile: { top: [[-500, 2000], [6000, 2500]] } }), S('nope', {})]);
await sc('shape-slant', 'open', [S(0, { slant: [5] }), S(1, { slant: [3, -4] }), S(2, { slant: [0] }), S(2, { slant: [70] }), S(2, { slant: [1, 2, 3] }), S(2, { slant: [30, 'x'] }), S(0, { slant: null })]);
await sc('shape-attach-errors', 'open', [S(0, { attachTop: 'nope' }), S(0, { attachBase: 'nope' }), S(0, { attachTop: '' }), S(0, { attachTop: null })]);
await sc('shape-open-then-add', 'open', [S(0, { profile: { top: [[0, 2400], [6000, 2400]] } }), A(0, { ...ok, sill: 2000, height: 1000 }), A(0, { offset: 3000, width: 800, height: 900, sill: 900, lintel: lin }), { fn: 'read' }]);
await sc('slant-open', 'open', [A(0, ok), A(0, { ...ok, offset: 3000, head: { kind: 'arch', rise: 200 } }), S(0, { slant: [8] }), { fn: 'read' }, A(0, { ...ok, offset: 4500, width: 700 }), S(0, { slant: [-6, -6] }), A(0, { ...ok, offset: 2000, lintel: lin })]);
await sc('slant-curved', 'open', [A(5, { offset: 500, width: 800, height: 1000, sill: 600 }), S(5, { slant: [6] })]);
await sc('slant-ab', 'ab', [S(0, { slant: [5] }), { fn: 'regen', storey: 0 }]);
await sc('shapes-several', 'open', [{ fn: 'shapes', walls: [0, 1, 2], ch: { slant: [4] } }, { fn: 'shapes', walls: [0, 'nope', 3], ch: { profile: { top: [[0, 2500], [3000, 2700]] } } }, { fn: 'shapes', walls: ['nope'], ch: { slant: [2] } }, { fn: 'shapes', walls: [], ch: { slant: [2] } }]);
await sc('shape-in', 'open', [{ fn: 'shapeIn', wall: 0, ch: { slant: [3] } }, { fn: 'shapeIn', wall: 5, ch: { profile: { top: [[0, 2500], [2000, 2600]] } } }]);
await sc('shape-pinned', 'open', [S(1, { slant: [3] }), S(1, {}), S(1, { slant: null })], { pinWall: 1 });
await sc('shape-pinned-same', 'open', [S(1, { profile: null }), S(1, { slant: [0] })], { pinWall: 1 });
await sc('shape-regen-thickness', 'open', [A(0, { ...ok, head: { kind: 'arch', rise: 200 }, lintel: lin, reveal: rev }), { fn: 'update', wall: 0, changes: { typeKey: 'cmu-8' } }, { fn: 'regen', storey: 0 }, { fn: 'read' }]);
await sc('shape-regen-thickness-slant', 'open', [S(0, { slant: [4] }), A(0, ok), { fn: 'update', wall: 0, changes: { typeKey: 'concrete-200' } }, { fn: 'regen', storey: 0 }, { fn: 'read' }]);
await sc('taper-open', 'open', [{ fn: 'update', wall: 0, changes: { taper: { ts: 300, te: 200 } } }, A(0, { ...ok, lintel: lin }), A(0, { ...ok, offset: 3000, head: { kind: 'arch', rise: 200 } }), { fn: 'read' }]);

const G = (wall, step, f) => ({ fn: 'groundBottom', wall, step, f });
await sc('ground-bottom', 'open', [G(0, 200, { kind: 'slope', z0: 100, kx: 0.05, ky: 0 }), G(0, 1000, { kind: 'slope', z0: -300, kx: 0.1, ky: 0.02 }), G(0, 200, { kind: 'steps', z0: 0, step: 450, rise: 120 }), G(0, 500, { kind: 'hole', z0: 0, kx: 0.01, from: 1000, to: 4000 }),
  G(0, 500, { kind: 'none' }), G(1, 200, { kind: 'slope', z0: 5, kx: 0, ky: 0.03 }), G(2, 7000, { kind: 'slope', z0: 5, kx: -0.02, ky: 0 }), G(0, 20, { kind: 'slope', z0: 0, kx: 0.001, ky: 0 }), G(4, 333, { kind: 'steps', z0: 10, step: 100, rise: 33.3 })]);
await sc('ground-base', 'open', [{ fn: 'readGround', wall: 0 }, { fn: 'ground', wall: 0, args: { onGround: true } }, { fn: 'ground', wall: 0, args: { onGround: false } }, { fn: 'ground', wall: 5, args: { onGround: false } }, { fn: 'ground', wall: 0, args: { onGround: false, step: 10 } },
  { fn: 'ground', wall: 0, args: { onGround: false, step: 6000 } }, { fn: 'ground', wall: 0, args: { onGround: false, step: 450 } }, { fn: 'readGround', wall: 0 }, { fn: 'ground', wall: 'nope', args: {} }, { fn: 'ground', wall: 0, args: { onGround: true, step: 450 } }]);
await sc('ground-base-pinned', 'open', [{ fn: 'ground', wall: 1, args: { onGround: false } }], { pinWall: 1 });

const Cp = (src, dst, attach) => ({ fn: 'copy', src, dst, attach });
await sc('copy-shape', 'open', [S(0, { profile: { top: [[0, 2500], [6000, 2700]] }, slant: [3] }), A(0, ok), A(0, { ...ok, offset: 3000, head: { kind: 'arch', rise: 200 }, lintel: lin }), Cp(0, 2), { fn: 'regen', storey: 0, force: [2] }, { fn: 'read' }]);
await sc('copy-shape-plain', 'open', [A(0, ok), Cp(0, 1), Cp(1, 2), Cp(0, 'nope')]);
await sc('copy-shape-nofit', 'open', [A(1, { offset: 3000, width: 900, height: 1200, sill: 900 }), Cp(1, 4)]);
await sc('copy-shape-curved', 'open', [A(5, { offset: 500, width: 800, height: 1000, sill: 600 }), Cp(5, 6), Cp(0, 5)]);
await sc('copy-shape-levels', 'open', [A(0, ok), S(0, { slant: [2] }), Cp(0, 5), Cp(0, 6)]);

const M = (wall, changes) => ({ fn: 'move', wall, changes });
await sc('move-slide', 'open', [A(0, ok), A(0, { ...ok, offset: 3500 }), M(0, { a: [500, 0] }), { fn: 'read' }]);
await sc('move-end', 'open', [A(0, ok), M(0, { b: [4000, 0] }), M(0, { b: [3000, 0] }), { fn: 'read' }]);
await sc('move-shorter-nofit', 'open', [A(0, { ...ok, offset: 4500 }), M(0, { b: [3000, 0] })]);
await sc('move-curved', 'open', [A(5, { offset: 500, width: 800, height: 1000, sill: 600 }), M(5, { b: [4500, 100] }), { fn: 'read' }, M(5, { a: [200, 0] }), { fn: 'read' }]);
await sc('move-turn', 'open', [A(0, ok), M(0, { b: [6000, 300] }), { fn: 'read' }]);
await sc('move-ab', 'ab', [A(0, { offset: 3800, width: 800, height: 900, sill: 900 }), M(0, { a: [500, 0] }), { fn: 'read' }]);

const info = Object.fromEntries(Object.entries(bases).map(([k, v]) => [k, { walls: v.walls, levels: v.levels, wallIds: v.wallIds }]));
const groups = { wall_openings_oracle: /^(add|change|remove|to-)/, wall_shape_ops_oracle: /^(shape|slant|taper)/, wall_ground_copy_oracle: /^(ground|copy|move)/ };
for (const [f, re] of Object.entries(groups)) {
  fs.writeFileSync(path.join(out, f + '.json'), JSON.stringify({ info, scenarios: scenarios.filter((n) => re.test(n.name)) }));
  console.log(f, fs.statSync(path.join(out, f + '.json')).size, scenarios.filter((n) => re.test(n.name)).length);
}
console.log('threw', scenarios.filter((n) => n.op.threw).map((n) => n.name + ':' + n.op.threw).join(' | '));
for (const n of scenarios) { const r = n.op.result?.results || []; console.log(n.name.padEnd(28), r.map((x) => (x.threw ? 'E[' + x.threw.slice(0, 22) + ']' : 'ok')).join(' ')); }
