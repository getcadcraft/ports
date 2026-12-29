// Oracle for plan2d_walls.rs (plan2d/walls.js and walls/joinstyle.js; CadCraft 0.17.0):
//   node plan2d_walls_oracle.mjs <0.17.0 app dir> > data/plan2d_walls_oracle.json
import path from 'node:path';
const APP = process.argv[2];
const W = await import(path.join(APP, 'plan2d/walls.js'));
const J = await import(path.join(APP, 'walls/joinstyle.js'));
const fix = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? String(x) : x === undefined ? null : x)));

const door = (at, w, o = {}) => ({ k: 'door', st: 'single', at, w, hinge: 's', sw: 1, open: 90, ...o });
const win = (at, w, o = {}) => ({ k: 'window', st: 'fixed', at, w, hinge: 's', sw: 1, open: 90, ...o });
const wall = (id, x, y, bx, by, t, ops = [], extra = {}, ref = {}) =>
  W.withWallData({ id, type: 'insert', block: 'W' + id, x, y, rot: 0, sx: 1, sy: 1, ...ref }, { v: 1, a: [0, 0], b: [bx, by], t, f: '', ops, ...extra });

// ---- scenes: arrays of wall entities
const scenes = {};
scenes.lcorner = [wall(1, 0, 0, 100, 0, 10, [door(30, 20)]), wall(2, 100, 0, 0, 80, 10, [], {}, {}), wall(3, 0, 0, 0, 0, 10)];
// two walls meeting at a right angle at (100,0)
scenes.corner = [wall(1, 0, 0, 100, 0, 10, [door(30, 20), win(75, 10)], { f: 'solid' }), wall(2, 100, 0, 0, 100, 10, [], { f: 'solid' })];
scenes.t = [wall(1, 0, 0, 200, 0, 10, [], { f: 'solid' }), wall(2, 100, 0, 0, 80, 10, [], { f: 'solid' }), wall(3, 100, 0, 0, -80, 10)];
scenes.x = [wall(1, 0, 0, 200, 0, 10, [win(50, 20, { st: 'sliding' })], { f: 'ANSI31' }), wall(2, 100, -100, 0, 200, 10, [], { f: 'solid' })];
scenes.hub = [wall(1, 0, 0, 100, 0, 10, [], { f: 'solid' }), wall(2, 100, 0, 0, 100, 10, [], { f: 'solid' }), wall(3, 100, 0, 100, -100, 10, [], { f: 'solid' }), wall(4, 100, 0, 80, 80, 10, [], { f: 'solid' })];
scenes.step = [wall(1, 0, 0, 100, 0, 20, [], { f: 'solid' }), wall(2, 100, 0, 100, 0, 8, [], { f: 'solid' })];
scenes.styled = [
  wall(1, 0, 0, 100, 0, 10, [], { g: 'wallAAAA', jn: [{ o: 'wallBBBB', me: 'end', ot: 'start', k: 'L', st: 'butt', th: 1 }] }),
  wall(2, 100, 0, 0, 100, 10, [], { g: 'wallBBBB', jn: [{ o: 'wallAAAA', me: 'start', ot: 'end', k: 'L', st: 'butt', th: 0 }] }),
  wall(3, 300, 0, 100, 0, 10, [], { g: 'wallCCCC', jn: [{ o: 'wallDDDD', me: 'end', ot: 'start', k: 'L', st: 'square', th: 1 }] }),
  wall(4, 400, 0, 100, 40, 10, [], { g: 'wallDDDD', jn: [{ o: 'wallCCCC', me: 'start', ot: 'end', k: 'L', st: 'square', th: 0 }] }),
];
scenes.openings = [
  wall(1, 0, 0, 400, 0, 12, [
    door(30, 30, { st: 'single', fw: 3, fd: 6, lt: 2, sk: 'darc', open: 45 }), door(90, 40, { st: 'double', sk: 'dline', hinge: 'e', sw: -1 }), door(140, 30, { st: 'sliding' }),
    door(200, 30, { st: 'pocket', open: 30, lt: 2 }), door(250, 30, { st: 'opening' }), win(300, 30, { st: 'casement', mc: 3, tr: 1, sd: 4, fw: 4 }), win(350, 30, { st: 'sliding', mc: 1 }), door(390, 40, { st: 'single' }),
  ], { f: 'solid' }),
];
scenes.moved = [wall(1, 10, 20, 100, 0, 10, [door(30, 20, { lt: 2, fw: 2 })], { f: 'solid', lj: 'l', jo: 'ab', h: [{ kind: 'line', id: 'h1', x: 1 }] }, { rot: Math.PI / 6, sx: 2, sy: 2 }),
  wall(2, 0, 0, 50, 0, 10, [door(10, 10, { sw: -1 })], {}, { sx: 1, sy: -1, rot: 1 }), wall(3, 0, 0, 50, 0, 10, [], {}, { sx: 0, sy: 0 })];

const out = { scenes: {}, clean: [], follow: [], snap: [], offset: [], place: [], grips: [], hold: [], corner: [], tokens: [], text: [] };
for (const [name, ents] of Object.entries(scenes)) {
  const models = ents.map((e) => W.model(e));
  const res = { ents: fix(ents), models: fix(models), geom: [], canon: [] };
  models.forEach((m, i) => {
    if (!m) { res.geom.push(null); return; }
    res.geom.push(fix(W.geometry(m, models.filter(Boolean))));
    res.canon.push(fix(W.canonical(ents[i], m)));
  });
  out.scenes[name] = res;
}
// hostile data
const raws = [null, 5, 'x', [], {}, { a: [0, 0], b: [1, 1], t: 0 }, { a: [0, 0], b: [1, 1], t: -1 }, { a: [0, 0], b: [1, 'x'], t: 1 }, { a: [0, 0], b: [1, 1], t: 5, f: 'x'.repeat(100), g: 'abc', ops: 7 },
  { a: [0, 0], b: [1, 1], t: 5, g: 'abc_-123', ops: [null, 5, { k: 'door', at: 1, w: 2 }, { k: 'window', at: 1, w: 2, st: 'sliding', mc: 99, tr: 'yes', sd: 2, fw: -1, sk: 'arc' }, { k: 'door', at: 'x', w: 2 }, { k: 'door', at: 1, w: 0 }, { k: 'door', at: 1, w: 2, open: 500, sw: -1, hinge: 'e', sk: 'none', st: 'bogus' }, { k: 'wall', at: 1, w: 1 }], jn: [{ o: 'abc', me: 'start', ot: 'end', st: 'butt', th: 2 }, { o: 'abc', me: 'mid', ot: 'start' }, { o: 'abc', me: 'mid', ot: 'mid' }, { o: 5, me: 'mid', ot: 'mid' }, null, { o: 'q', me: 'mid', ot: 'end', st: 'butt' }, { o: 'a'.repeat(60), me: 'end', ot: 'end', st: 'square' }], jo: 'ab', lj: 'x', h: [{ kind: 'dim', id: 'a', z: [1] }, { kind: 'bad', id: 'a' }, null, { kind: 'end' }] },
  { a: [0, 0], b: [1, 1], t: 5, jo: 'b', lj: 'r', h: [] }, { a: [1e308, 0], b: [0, 0], t: 5 }];
for (const r of raws) out.clean.push({ raw: fix(r), out: fix(W.cleanWall(r)) });
// withWallData text
{
  const e = { id: 9, type: 'insert', block: 'W9', x: 0, y: 0 };
  const data = { v: 1, a: [0, 0], b: [10, 0], t: 1, f: 'caf\u00e9 \u{1F600} \u4e2d', ops: [] };
  for (let i = 0; i < 30; i++) data.ops.push(door(i, 1));
  const w = W.withWallData(e, data);
  out.text.push({ e: fix(e), data: fix(data), out: fix(w), back: fix(W.wallData(w)) });
  out.text.push({ e: fix({ ...e, xd: { OTHER: [[1000, 'z']], CADCRAFT_WALL: [[1000, '{bad'], [1070, 5]] } }), data: fix(data), out: fix(W.wallData({ ...e, xd: { CADCRAFT_WALL: [[1000, '{bad']] } })), back: null });
  out.text.push({ e: fix({ ...e, xd: { CADCRAFT_WALL: [[1000, '{"a":[0,0],"b":[3,0],"t":2,'], ['1000', '"ops":[]}'], [1070, 5]] } }) });
  out.text[2].back = fix(W.wallData(out.text[2].e));
  out.text[2].isWall = W.isWall(out.text[2].e);
}
// followMoves
{
  const L = (id, ax, ay, bx, by, t = 10) => ({ id, a: { x: ax, y: ay }, b: { x: bx, y: by }, t });
  const walls = [L(1, 0, 0, 100, 0), L(2, 100, 0, 100, 100), L(3, 50, 0, 50, 60), L(4, 200, 200, 300, 200), L(5, 100, 100, 0, 100)];
  const ch = [{ id: 1, a0: { x: 0, y: 0 }, b0: { x: 100, y: 0 }, a1: { x: 0, y: 10 }, b1: { x: 100, y: 30 } }];
  const run = (changes, ws, joined, key) => out.follow.push({ changes, walls: ws, joined: joined && joined.map((p) => p.slice()), key, out: fix([...W.followMoves(changes, ws, joined ? (a, b) => joined.some((p) => (p[0] === a && p[1] === b) || (p[0] === b && p[1] === a)) : null)].map(([id, v]) => [id, v.a, v.b])) });
  run(ch, walls, null);
  run(ch, walls, [[1, 2]]);
  run(ch, walls, [[1, 3], [2, 5]]);
  run([{ id: 1, a0: { x: 0, y: 0 }, b0: { x: 100, y: 0 }, a1: { x: 0, y: 0 }, b1: { x: 100, y: 0 } }], walls, null);
  run([ch[0], { id: 2, a0: { x: 100, y: 0 }, b0: { x: 100, y: 100 }, a1: { x: 120, y: 0 }, b1: { x: 120, y: 100 } }], walls, null);
  run([{ id: 3, a0: { x: 50, y: 0 }, b0: { x: 50, y: 60 }, a1: { x: 50, y: 0 }, b1: { x: 90, y: 60 } }], walls, null);
  // SnapEnd
  for (const [p, reach, skip] of [[{ x: 3, y: 2 }, 5, null], [{ x: 50, y: 4 }, 2, null], [{ x: 50, y: 4 }, 2, 1], [{ x: 150, y: 150 }, 5, null], [{ x: 100, y: 50 }, 1, null], [{ x: 99, y: 99 }, 0, 2], [{ x: 0, y: 0 }, 5, 1]])
    out.snap.push({ p, walls, reach, skip, out: fix(W.snapEnd(p, walls, reach, skip)) });
  const sq = [{ x: 0, y: 0 }, { x: 100, y: 0 }, { x: 100, y: 100 }, { x: 0, y: 100 }];
  for (const [pts, d, closed] of [[sq, 5, false], [sq, 5, true], [sq, -5, true], [sq, 0, true], [sq.slice(0, 2), 5, false], [sq.slice(0, 1), 5, false], [[{ x: 0, y: 0 }, { x: 10, y: 0 }, { x: 20, y: 0 }], 3, false], [[{ x: 0, y: 0 }, { x: 10, y: 0 }, { x: 0, y: 0 }], 3, false], [[{ x: 0, y: 0 }, { x: 0, y: 0 }, { x: 5, y: 5 }], 3, true]])
    out.offset.push({ pts, d, closed, out: fix(W.offsetChain(pts, d, closed)) });
}
// place, fits, grips, hold
{
  const sc = scenes.openings, ent = sc[0], m = W.model(ent);
  for (const p of [{ x: 10, y: 3 }, { x: -10, y: -3 }, { x: 500, y: 0 }, { x: 200, y: -1 }]) out.place.push({ p, out: fix(W.placeAt(m, p)) });
  const ops = [door(200, 30), door(10, 30), door(195, 30, { st: 'pocket' }), door(380, 60), win(250, 500), door(30, 30, { st: 'pocket', hinge: 'e' }), door(395, 30, { st: 'pocket', hinge: 'e' }), door(390, 40), door(60, 20)];
  ops.forEach((op, i) => { for (const skip of [-1, 3]) out.place.push({ op, skip, fit: W.fits(m, op, skip) === true ? 'yes' : W.fits(m, op, skip) }); });
  const e2 = scenes.moved[0], m2 = W.model(e2);
  for (const [ent2, only] of [[ent, null], [ent, [0, 5]], [ent, []], [e2, null], [scenes.moved[1], null], [{ type: 'line' }, null]]) {
    const gs = W.wallGrips(ent2, only && new Set(only));
    out.grips.push({ e: fix(ent2), only, grips: fix(gs), moves: [], acts: [] });
    const g = out.grips[out.grips.length - 1];
    for (const k of gs.map((x) => x.key).concat(['wall:op:99', 'wall:zz', 'wall:op:', 'wall:swing:0x'])) {
      g.moves.push({ key: k, to: { x: 33.5, y: -7.25 }, out: fix(W.wallGripMove(ent2, k, { x: 33.5, y: -7.25 })) });
      g.moves.push({ key: k, to: { x: 1000, y: 0 }, out: fix(W.wallGripMove(ent2, k, { x: 1000, y: 0 })) });
      g.acts.push({ key: k, out: fix(W.wallGripAct(ent2, k)) });
    }
  }
  // holdOpenings: stretch the wall's b end
  const base = scenes.openings[0], m0 = W.model(base);
  for (const [bx, keep] of [[300, null], [500, null], [500, [0]], [400, null], [400.0000000001, null]]) {
    const e1 = W.wallGripMove(base, 'wall:b', { x: bx, y: 0 }), m1 = W.model(e1);
    out.hold.push({ e1: fix(e1), bx, keep, out: fix(W.holdOpenings(m0, m1, keep && new Set(keep))), w1: fix(m1) });
  }
  const e1 = W.wallGripMove(base, 'wall:a', { x: -50, y: 0 }); out.hold.push({ e1: fix(e1), a: -50, keep: null, out: fix(W.holdOpenings(m0, W.model(e1), null)), w1: fix(W.model(e1)) });
  const e3 = W.wallGripMove(base, 'wall:mid', { x: 50, y: 10 }); out.hold.push({ e1: fix(e3), mid: 1, keep: null, out: fix(W.holdOpenings(m0, W.model(e3), null)), w1: fix(W.model(e3)) });
  out.hold.push({ none: 1, e1: null, out: fix(W.holdOpenings(null, m0, null)) });
}
// corners
{
  const dirs = (deg) => [Math.cos(deg * Math.PI / 180), Math.sin(deg * Math.PI / 180)];
  for (const ang of [90, 60, 120, 20, 170, 180, 45, 135, 100, 80, 10, 0]) for (const style of ['mitre', 'butt', 'square', 'x']) for (const through of ['a', 'b']) {
    const A = { p: [5, 5], d: dirs(0), h: 5 }, B = { p: [5, 5], d: dirs(ang), h: 3 + (ang % 7) };
    out.corner.push({ A, B, style, through, tol: 1, out: fix(J.cornerEnds(A, B, { style, through, tol: 1 })) });
  }
  out.corner.push({ A: { p: [0, 0], d: [1, 0], h: 5 }, B: { p: [0, 0], d: [0, -1], h: 5 }, style: 'butt', through: 'a', tol: 0.5, out: fix(J.cornerEnds({ p: [0, 0], d: [1, 0], h: 5 }, { p: [0, 0], d: [0, -1], h: 5 }, { style: 'butt', through: 'a', tol: 0.5 })) });
  for (const t of ['', 'butt', 'butt 2', 'square 1', 'x butt 2 y', 'CadCraft join L butt 1', 'CadCraft join L square 2', 'buttx', 'butt 3', 'butt 12', 'butt\t2', 'abutt', ' square', 'square  1', 'butt\u00a02', 'square\n', null, undefined, 'butt 1 butt 2', 'x\u2028square 2'])
    out.tokens.push({ t: t === undefined ? null : t, out: fix(J.parseStyleToken(t)) });
  for (const [s, th] of [['mitre', 1], ['butt', 1], ['butt', 2], ['square', 2], ['square', 3], ['x', 1], [undefined, undefined]]) out.tokens.push({ style: s ?? null, through: th ?? null, token: s === undefined ? J.styleToken() : J.styleToken({ style: s, through: th }) });
  for (const s of ['mitre', 'butt', 'square', 'zz']) out.tokens.push({ next: s, out: J.nextStyle(s) });
}
console.log(JSON.stringify(out));
