// Oracle for dimassoc_ext.rs (dims-assoc.js 0.17.0: ties to walls, block references and 3D solids; followSolids; hostAt):
//   node dimassoc_ext_oracle.mjs <0.17.0 app dir> > data/dimassoc_ext_oracle.json
// Each scenario is a script of steps run on the real Doc of the JavaScript (with installDimAssoc); after every top-level step the
// dimensions (points, line position, ties with the host named by its id, not by its random token) and the notes are recorded. The
// Rust test replays the same scripts. Tokens are random in JS, so ties are written as { host: id, g, p, w, m, d, r }.
import path from 'node:path';
import fs from 'node:fs';
import { pathToFileURL } from 'node:url';
const APP = process.argv[2];
const imp = (f) => import(pathToFileURL(path.join(APP, f)).href);
const I18n = await imp('i18n.js'); I18n.init({ strings: JSON.parse(fs.readFileSync(path.join(APP, 'lang/en.json'), 'utf8')) });
const { Doc } = await imp('doc.js');
const DA = await imp('dims-assoc.js');
const W = await imp('plan2d/walls.js');
const M = await imp('m3d/model.js');
const V = await imp('m3d/vec.js');
const DS = await imp('dims-solid.js');
DA.installDimAssoc(Doc);
const fix = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? String(x) : x === undefined ? null : x)));
const P = (x, y) => ({ x, y });
const COORDS = ['x', 'y', 'x1', 'y1', 'x2', 'y2', 'cx', 'cy'];
const POINTS = ['p1', 'p2', 'c', 'loc', 'tp'];
const tokOf = (e) => e?.xd?.CADCRAFT_DSRC?.[0]?.[1] ?? null;

function translate(e, dx, dy) {
  const o = JSON.parse(JSON.stringify(e)); delete o.id;
  for (const k of COORDS) if (typeof o[k] === 'number') o[k] += k.startsWith('x') || k === 'cx' ? dx : dy;
  for (const k of POINTS) if (o[k]) { o[k].x += dx; o[k].y += dy; }
  if (o.pts) for (const p of o.pts) { p.x += dx; p.y += dy; }
  return o;
}
function wallEnt(a, b, t, extra = {}) { return W.canonical({ type: 'insert', layer: '0', block: 'WALLBLK', ...extra }, { a: P(a[0], a[1]), b: P(b[0], b[1]), t, f: '', ops: [] }); }
const dim = (kind, p1, p2, loc, extra = {}) => ({ type: 'dim', layer: '0', kind, p1: P(...p1), ...(p2 ? { p2: P(...p2) } : {}), loc: P(...loc), rot: 0, text: '', ...extra });

function canonAssoc(doc, d) {
  const hosts = new Map();
  for (const e of doc.model.values()) { const t = tokOf(e); if (t) hosts.set(t, e.id); }
  const out = {};
  for (const [k, L] of Object.entries(d.assoc || {})) {
    const o = { g: L.g ?? null, host: hosts.has(L.t) ? hosts.get(L.t) : /^i\d/.test(L.t) ? 'solid:' + L.t : null };
    for (const x of ['p', 'w', 'm', 'd', 'r']) if (L[x] !== undefined) o[x] = L[x];
    out[k] = o;
  }
  return out;
}
function state(doc, notes) {
  const dims = [], ents = [];
  for (const e of doc.model.values()) {
    if (e.type === 'dim') { const o = { id: e.id, kind: e.kind, assoc: canonAssoc(doc, e) }; for (const k of POINTS) if (e[k]) o[k] = e[k]; dims.push(o); }
    else { const o = { id: e.id, type: e.type, hostTok: !!tokOf(e) }; for (const k of [...COORDS, 'rot']) if (typeof e[k] === 'number') o[k] = e[k]; ents.push(o); }
  }
  return fix({ dims, ents, notes: notes.slice() });
}

function run(name, setup) {
  const doc = new Doc();
  const notes = [];
  doc.onNote = (m) => notes.push(m);
  const sc = { name, setup: [], steps: [] };
  const exec = (step) => {
    const r = {};
    switch (Object.keys(step)[0]) {
      case 'add': r.id = doc.add(JSON.parse(JSON.stringify(step.add))).id; break;
      case 'patch': {
        const e = doc.get(step.patch); const p = JSON.parse(JSON.stringify(step.with)); const n = { ...e, ...p };
        if (p.wall) { delete n.wall; n.xd = { ...(n.xd || {}), CADCRAFT_WALL: [[1000, JSON.stringify(p.wall)]] }; }
        doc.update(e.id, n); break;
      }
      case 'move': doc.update(step.move, { ...translate(doc.get(step.move), step.dx, step.dy), id: step.move }); break;
      case 'copy': r.id = doc.add(translate(doc.get(step.copy), step.dx, step.dy)).id; break;
      case 'erase': doc.remove(step.erase); break;
      case 'tieWalls': doc.update(step.tieWalls, DA.tieToWalls(doc, doc.get(step.tieWalls))); break;
      case 'tieBlocks': DA.tieToBlocks(doc, doc.get(step.tieBlocks), step.refs); break;
      case 'tieSolids': DA.tieToSolids(doc, doc.get(step.tieSolids), step.zs || [], step.extra || null); break;
      case 'm3': {
        const m = doc.model3d, before = m.snapshot();
        m.change(step.m3.label, () => { for (const o of step.m3.do) { const i = m.root.insts.get(o.iid); if (o.erase) m.root.insts.delete(o.iid); else i.m = V.mmul(o.m, i.m); } });
        step.m3.before = before; step.m3.after = m.snapshot(); break;
      }
      case 'undo': doc.undo(); break;
      case 'redo': doc.redo(); break;
      case 'reassoc': r.out = fix(DA.reassociate(doc, step.reassoc, step.picks)); break;
      case 'hostAt': r.out = fix(DA.hostAt(doc, P(...step.hostAt), step.except ?? null)); break;
      case 'features': r.out = fix(DA.features(doc.get(step.features), doc.blocks)); break;
      case 'point': r.out = fix(DA.featurePoint(doc.get(step.point), step.g, doc.blocks)); break;
      case 'disassoc': r.out = DA.disassociate(doc, step.disassoc); break;
      default: throw new Error('step ' + JSON.stringify(step));
    }
    return r;
  };
  const top = (step) => {
    notes.length = 0;
    let r;
    if (step.group) { r = {}; doc.change('g', () => { r.ids = step.group.map((s) => exec(s).id ?? null); }); }
    else if (['add', 'patch', 'move', 'copy', 'erase', 'tieWalls', 'tieBlocks', 'tieSolids', 'm3'].includes(Object.keys(step)[0])) { let o; doc.change('s', () => { o = exec(step); }); r = o; }
    else r = exec(step);
    sc.steps.push({ step: JSON.parse(JSON.stringify(step)), id: r.id ?? null, ids: r.ids ?? null, out: r.out ?? null, state: state(doc, notes) });
  };
  setup({ top, doc });
  return sc;
}
const out = { scenarios: [] };

// ---- walls
out.scenarios.push(run('walls', ({ top, doc }) => {
  top({ add: wallEnt([0, 0], [4000, 0], 200) });          // 1
  top({ add: wallEnt([4000, 0], [4000, 3000], 200) });    // 2
  top({ add: dim('linear', [0, 0], [4000, 0], [0, -500]) });          // 3: ends 'wa' 'wb'
  top({ add: dim('linear', [2000, 0], [4000, 0], [0, -800]) });       // 4: middle 'wm' and corner 'wb' (also on wall 2)
  top({ add: dim('aligned', [1000, 0], [4000, 3000], [0, 0]) });      // 5: 'wt' along wall 1; corner of wall 2 end
  top({ add: dim('linear', [4000, 0], [4000, 3000], [4500, 0], { rot: Math.PI / 2 }) });   // 6: corner T across wall 2
  top({ add: dim('linear', [123, 456], [789, 12], [0, 0]) });        // 7: off any wall
  for (const id of [3, 4, 5, 6, 7]) top({ tieWalls: id });
  top({ features: 1 }); top({ features: 2 }); top({ point: 1, g: 'wt500000000000000' }); top({ point: 1, g: 'wt1' }); top({ point: 1, g: 'wtx' });
  top({ hostAt: [2000, 0] }); top({ hostAt: [4000, 0] }); top({ hostAt: [4000, 0], except: 2 }); top({ hostAt: [1, 1] });
  top({ move: 1, dx: 0, dy: 300 });                    // wall 1 moves: its dimensions follow
  top({ patch: 2, with: { wall: { v: 1, a: [0, 0], b: [0, 4000], t: 200, f: '', ops: [] } } });   // wall 2 lengthened
  top({ copy: 1, dx: 0, dy: 5000 });                  // the wall alone, copied: its token must not be shared
  top({ group: [{ copy: 1, dx: 0, dy: 7000 }, { copy: 3, dx: 0, dy: 7000 }] });   // wall and dimension copied together
  top({ undo: 1 }); top({ redo: 1 });
  top({ patch: 1, with: { wall: { v: 1, a: [0, 0], b: [2000, 0], t: 200, f: '', ops: [] } } });   // cut in two: wall 1 shortens...
  top({ add: wallEnt([2000, 300], [4000, 300], 200) });                                           // ...and the other half is a new wall
  top({ erase: 2 });                                                                                  // an erased host ends its ties
  top({ disassoc: [3, 4, 99] });
}));
// the cut made in one change
out.scenarios.push(run('wallcut', ({ top }) => {
  top({ add: wallEnt([0, 0], [4000, 0], 200) });
  top({ add: dim('linear', [0, 0], [3000, 0], [0, -500]) });
  top({ tieWalls: 2 });
  top({ group: [{ patch: 1, with: { wall: { v: 1, a: [0, 0], b: [2000, 0], t: 200, f: '', ops: [] } } }, { add: wallEnt([2000, 0], [4000, 0], 200) }] });
}));
// a wall that is rotated and scaled; a hidden layer; hostile ties
out.scenarios.push(run('wallodd', ({ top, doc }) => {
  top({ add: wallEnt([0, 0], [3000, 0], 150, { rot: 0.5, sx: 2, sy: 2, x: 100, y: 100 }) });
  const m = W.model(doc.get(1));
  top({ add: dim('aligned', [m.a.x, m.a.y], [m.b.x, m.b.y], [0, 0]) });
  top({ tieWalls: 2 });
  top({ move: 1, dx: 10, dy: -20 });
  top({ add: dim('linear', [0, 0], [1, 1], [0, 0], { assoc: { p1: { t: 'nohost', g: 'wt999999999999999' }, p2: { t: 'x'.repeat(41), g: 'wa' }, c: { t: 'ok', g: 'sv1' } } }) });
  top({ move: 3, dx: 5, dy: 5 });
  top({ add: { type: 'dim', layer: '0', kind: 'linear', loc: P(0, 0), rot: 0 } }); top({ tieWalls: 4 });
  top({ add: dim('radial', [0, 0], null, [0, 0]) }); top({ tieWalls: 5 });
}));

// ---- block references
out.scenarios.push(run('blocks', ({ top, doc }) => {
  out.blocks = { FRAME: { name: 'FRAME', base: P(0, 0), entities: [
    { type: 'line', layer: '0', x1: 0, y1: 0, x2: 100, y2: 0 }, { type: 'line', layer: '0', x1: 100, y1: 0, x2: 100, y2: 60 },
    { type: 'line', layer: '0', x1: 100, y1: 60, x2: 0, y2: 60 }, { type: 'line', layer: '0', x1: 0, y1: 60, x2: 0, y2: 0 },
    { type: 'circle', layer: '0', cx: 20, cy: 30, r: 5 }, { type: 'circle', layer: '0', cx: 80, cy: 30, r: 5 }] } };
  doc.blocks.set('FRAME', out.blocks.FRAME);
  top({ add: { type: 'insert', layer: '0', block: 'FRAME', x: 500, y: 400, rot: 0.3, sx: 1, sy: 1 } });        // 1
  top({ add: { type: 'insert', layer: '0', block: 'FRAME', x: 900, y: 400, rot: 0, sx: 2, sy: 1 } });          // 2: scaled unevenly: no holes
  top({ add: { type: 'insert', layer: '0', block: 'NOSUCH', x: 0, y: 0 } });                                   // 3
  top({ features: 1 }); top({ features: 2 }); top({ features: 3 });
  const f = DA.features(doc.get(1), doc.blocks);
  const q = Object.fromEntries(f.map((x) => [x.g, [x.x, x.y]]));
  top({ add: dim('linear', q.p, q.bc2, [0, 0]) });          // 4
  top({ add: dim('linear', q.bh0, q.bh1, [0, 0]) });        // 5
  top({ add: dim('aligned', q.bc0, [9999, 9999], [0, 0]) }); // 6: second point on nothing
  for (const id of [4, 5, 6]) top({ tieBlocks: id, refs: [1, 3, 99] });
  top({ hostAt: q.bh1 }); top({ hostAt: q.bc3 }); top({ hostAt: q.p, except: 1 });
  top({ move: 1, dx: 50, dy: -20 });
  top({ patch: 1, with: { rot: 1.1, sx: 1.5, sy: 1.5 } });
  top({ group: [{ copy: 1, dx: 1000, dy: 0 }, { copy: 4, dx: 1000, dy: 0 }] });
  top({ erase: 1 });
  top({ reassoc: 4, picks: { p1: { id: 2, g: 'bc1' } } });
  top({ reassoc: 6, picks: { p1: { id: 2, g: 'nope' }, p2: { id: 2, g: 'p' } } });
  top({ reassoc: 99, picks: {} });
}));

// ---- 3D solids
const K = 0.001;
function solidsDoc(doc) {
  const m = doc.model3d, ids = {};
  const faces = (def) => [...def.faces.keys()];
  m.change('build', () => {
    const box = m.newDef('group', 'Box');
    M.addPolygon(box, M.rectPts([0, 0, 0], [1, 0, 0], [0, 1, 0], 2, 1)); M.pushPull(box, faces(box).pop(), 1.5);
    ids.a = m.place(m.root, box.id, V.translation([1, 1, 0]));
    ids.b = m.place(m.root, box.id, V.translation([6, 1, 0]));
    const cyl = m.newDef('group', 'Cyl');
    const bot = M.ngonPts([0, 0, 0], [0, 0, 1], [1, 0, 0], 0.4, 16);
    M.addPolygon(cyl, bot); M.tagCurve(cyl, bot, 'circle', true); M.pushPull(cyl, faces(cyl).pop(), 0.7); M.tagCurve(cyl, bot.map((p) => [p[0], p[1], 0.7]), 'circle', true);
    ids.c = m.place(m.root, cyl.id, V.translation([10, 2, 0]));
  });
  return ids;
}
out.scenarios.push(run('solids', ({ top, doc }) => {
  const ids = solidsDoc(doc);
  out.solidsBefore = doc.model3d.snapshot();
  const rim = DS.rimAt(doc, P(10400, 2000), 5);
  top({ add: dim('linear', [1000, 1000], [3000, 1000], [0, 500]) });                 // 1: both ends on corners of box a
  top({ add: dim('aligned', [1000, 1000], [3000, 2000], [0, 0]) });                  // 2: opposite corners
  top({ add: dim('linear', [1000, 1000], [6000, 1000], [0, 1800], { tp: P(3500, 1800) }) });   // 3: across two boxes
  top({ add: dim('linear', [9, 9], [10, 10], [0, 0]) });                              // 4: nothing there
  top({ add: dim('radius', [10000, 2000], [10400, 2000], [10600, 2200], { c: P(10000, 2000) }) });   // 5
  top({ add: { type: 'dim', layer: '0', kind: 'linear', p1: P(1000, 1000), p2: P(3000, 1000), loc: P(0, 0), rot: 0 } });   // 6
  for (const id of [1, 2, 3, 4]) top({ tieSolids: id, zs: [0, 1500] });
  top({ tieSolids: 6, zs: [] });
  top({ reassoc: 5, picks: { o: { solid: rim.link } } });
  top({ reassoc: 1, picks: { p1: { solid: DS.featureAt(doc, P(3000, 2000)) } } });
  top({ hostAt: [1000, 1000] }); top({ hostAt: [10000, 2000] });
  top({ m3: { label: 'move', do: [{ iid: ids.a, m: V.translation([0.5, 0.25, 0]) }] } });      // the solid moves: ties follow, lines come along
  top({ m3: { label: 'turn', do: [{ iid: ids.a, m: V.rotation([0, 0, 1], 0.5, [1, 1, 0]) }] } });
  top({ m3: { label: 'move c', do: [{ iid: ids.c, m: V.translation([1, 0, 0]) }] } });
  top({ patch: 1, with: { p1: P(1500, 1100) } });                                                // moved by hand: the tie ends
  top({ group: [{ copy: 2, dx: 0, dy: 3000 }] });                                                // a copy of a dimension
  top({ undo: 1 }); top({ undo: 1 }); top({ redo: 1 });
  top({ m3: { label: 'erase', do: [{ iid: ids.b, erase: true }] } });                          // a corner is gone: note
  top({ m3: { label: 'erase', do: [{ iid: ids.c, erase: true }] } });
}));
out.scenarios.push(run('solidsplain', ({ top, doc }) => {   // in a drawing with no 3D model: nothing happens
  top({ add: dim('linear', [1000, 1000], [3000, 1000], [0, 500], { assoc: { p1: { t: 'i1', g: 'sv1', p: [0, 0, 0], w: [1, 1, 0], m: [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1], d: 'x' } } }) });
  top({ tieSolids: 1 });
  top({ move: 1, dx: 1, dy: 1 });
}));
process.stdout.write(JSON.stringify(out));
