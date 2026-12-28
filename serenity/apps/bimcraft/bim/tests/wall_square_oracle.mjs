// The Node oracle for walls/square.js (the join solver BimCraft's wall-square.js hands on; BimCraft 0.17.0). Writes tests/data/wall_square_oracle.json.
//   node tests/wall_square_oracle.mjs <out-dir> <scratch-dir> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs'; import { pathToFileURL } from 'node:url';
const REL = path.resolve(process.argv[4]);
const S = await import(pathToFileURL(path.join(REL, 'app/walls/square.js')).href);
const out = process.argv[2]; fs.mkdirSync(out, { recursive: true });
const tryit = (fn) => { try { const r = fn(); return { ok: r instanceof Map ? [...r].map(([g, m]) => [g, m]) : r === undefined ? null : r }; } catch (e) { return { threw: String(e.message) }; } };
const clean = (x) => JSON.parse(JSON.stringify(x, (k, v) => (typeof v === 'number' ? (Number.isFinite(v) ? Math.round(v * 1e10) / 1e10 : null) : v === undefined ? null : v)));
const dist = (p, q) => Math.hypot(p[0] - q[0], p[1] - q[1]);
const W = (guid, a, b, more = {}) => ({ guid, a, b, t: 200, bulge: 0, storey: 5, len: dist(a, b), extSide: 'left', ...more });
// stored join records, as the model keeps them (kind L: end+end, T: end+mid)
function withJoins(walls) {
  const rows = walls.map((w) => ({ ...w, joins: [] }));
  const posOf = (w, p) => (dist(w.a, p) <= 1 ? 'start' : dist(w.b, p) <= 1 ? 'end' : null);
  for (const w of rows) for (const o of rows) {
    if (o === w || o.storey !== w.storey) continue;
    for (const p of [w.a, w.b]) {
      const mine = posOf(w, p), theirs = posOf(o, p);
      if (mine && theirs) w.joins.push({ other: o.guid, pos: mine, otherPos: theirs, kind: 'L' });
      else if (mine && !o.bulge) {
        const L = dist(o.a, o.b), u = [(o.b[0] - o.a[0]) / L, (o.b[1] - o.a[1]) / L], rel = [p[0] - o.a[0], p[1] - o.a[1]], s = rel[0] * u[0] + rel[1] * u[1], d = Math.abs(u[0] * rel[1] - u[1] * rel[0]);
        if (s > 1 && s < L - 1 && d <= o.t / 2 + 1) w.joins.push({ other: o.guid, pos: mine, otherPos: 'mid', kind: 'T' });
      } else if (!mine && theirs && !w.bulge) { /* recorded from the other side */ }
    }
  }
  for (const w of rows) for (const o of rows) for (const j of [...o.joins]) if (j.other === w.guid && j.otherPos === 'mid' && !w.joins.some((x) => x.other === o.guid && x.pos === 'mid')) w.joins.push({ other: o.guid, pos: 'mid', otherPos: j.pos, kind: 'T' });
  return rows;
}
const room = (x0, y0, w, h, pre = 'r', more = {}) => [W(pre + 'S', [x0, y0], [x0 + w, y0], more), W(pre + 'E', [x0 + w, y0], [x0 + w, y0 + h], more), W(pre + 'N', [x0 + w, y0 + h], [x0, y0 + h], more), W(pre + 'W', [x0, y0 + h], [x0, y0], more)];
const scenes = [];
const plain = ['room', 'room+T', 'skew', 'curved'];
const add = (name, walls) => { if (plain.includes(name)) scenes.push({ name, walls: clean(walls) }); scenes.push({ name: name + '+joins', walls: clean(withJoins(walls)) }); };
add('room', room(0, 0, 5000, 4000));
scenes.push({ name: 'room-right', walls: clean(withJoins(room(0, 0, 5000, 4000, 'r', { extSide: 'right' }))) });
add('room+T', [...room(0, 0, 6000, 4000), W('P', [3000, 100], [3000, 4000 - 100], { t: 100 })]);
add('room+T-through', [...room(0, 0, 6000, 4000), W('P', [3000, 0], [3000, 4000], { t: 100 })]);
add('skew', [W('a', [0, 0], [5000, 20]), W('b', [5000, 20], [5030, 4000]), W('c', [5030, 4000], [-10, 4010]), W('d', [-10, 4010], [0, 0])]);
add('skew-big', [W('a', [0, 0], [5000, 300]), W('b', [5000, 300], [4800, 4000]), W('c', [4800, 4000], [0, 3900]), W('d', [0, 3900], [0, 0])]);
add('chain', [W('a', [0, 0], [3000, 0]), W('b', [3000, 0], [3000, 3000]), W('c', [3000, 3000], [6000, 3000])]);
add('curved', [W('a', [0, 0], [4000, 0]), W('b', [4000, 0], [4000, 3000], { bulge: 0.3 }), W('c', [4000, 3000], [0, 3000]), W('d', [0, 3000], [0, 0])]);
add('collinear', [W('a', [0, 0], [3000, 0]), W('b', [3000, 0], [6000, 0]), W('c', [6000, 0], [6000, 3000]), W('d', [6000, 3000], [0, 3000]), W('e', [0, 3000], [0, 0])]);
scenes.push({ name: 'node3', walls: clean(withJoins([W('a', [0, 0], [3000, 0]), W('b', [3000, 0], [6000, 0]), W('c', [3000, 0], [3000, 3000])])) }); add('node3', [W('a', [0, 0], [3000, 0]), W('b', [3000, 0], [6000, 0]), W('c', [3000, 0], [3000, 3000])]);
scenes.push({ name: 'two-levels', walls: clean(withJoins([...room(0, 0, 4000, 3000), ...room(0, 0, 4000, 3000, 'u').map((w) => ({ ...w, storey: 9 }))])) });
add('single', [W('a', [0, 0], [3000, 0])]);
add('rooms-side', [...room(0, 0, 4000, 3000), ...room(4000, 0, 3000, 3000, 's')]);
const cases = [];
const rec = (scene, fn, args, res) => cases.push(clean([scene, fn, args, res]));
for (const sc of scenes) {
  const walls = sc.walls, gs = walls.map((w) => w.guid);
  for (const g of [...gs.slice(0, 3), ...(sc.name === 'room' ? ['nope'] : [])]) {
    for (const d of [150, -2500, NaN]) rec(sc.name, 'squareMove', [g, d], tryit(() => S.squareMove(walls, g, d)));
    for (const prefer of gs.slice(0, 1)) rec(sc.name, 'squareMove', [g, 200, prefer], tryit(() => S.squareMove(walls, g, 200, { prefer })));
    rec(sc.name, 'squareUp', [g, 10], tryit(() => S.squareUp(walls, g)));
    rec(sc.name, 'offSquare', [g], tryit(() => S.offSquare(walls, g)));
    rec(sc.name, 'angleOf', [g], tryit(() => S.angleOf(walls, g)));
    for (const deg of [60, 90, 200, NaN]) rec(sc.name, 'setAngle', [g, deg], tryit(() => S.setAngle(walls, g, deg)));
    for (const from of S.MEASURE_FROM) {
      const w = walls.find((x) => x.guid === g);
      if (w) rec(sc.name, 'lengthFrom', [g, from], tryit(() => S.lengthFrom(walls, w, from)));
      for (const mm of [3000, 7000, -5]) {
        rec(sc.name, 'setLength', [g, mm, from], tryit(() => S.setLength(walls, g, mm, from)));
        for (const fixed of from === 'inside' ? [] : S.GROW) rec(sc.name, 'setLengthGrow', [g, mm, from, fixed], tryit(() => S.setLengthGrow(walls, g, mm, from, fixed)));
      }
      if (w) { rec(sc.name, 'roomSize', [g, from], tryit(() => S.roomSize(walls, w, from))); for (const mm of [3000]) rec(sc.name, 'setRoomSize', [g, mm, from], tryit(() => S.setRoomSize(walls, g, mm, from))); }
    }
    const w = walls.find((x) => x.guid === g);
    if (w) {
      rec(sc.name, 'oppositeWall', [g], tryit(() => S.oppositeWall(walls, w)?.guid ?? null));
      for (const fx of S.GROW) rec(sc.name, 'fixedPoint', [g, fx], tryit(() => S.fixedPoint(w, fx)));
      rec(sc.name, 'squareDistance', [g, [30, 40]], tryit(() => S.squareDistance(w, [30, 40])));
      for (const p of [[w.b[0] + 3, w.b[1] + 40], [w.a[0] + 10, w.a[1] + 600]]) for (const fixed of [w.a, w.b]) for (const round of [0]) rec(sc.name, 'squareSnap', [g, fixed, p, round], tryit(() => S.squareSnap(walls, w, fixed, p, { round })));
    }
    rec(sc.name, 'moveOutward', [g, 120], tryit(() => S.moveOutward(walls, g, 120)));
    for (const v of [[100, 0], [123, 456]]) rec(sc.name, 'moveJoined', [[[g, v]]], tryit(() => S.moveJoined(walls, new Map([[g, v]]))));
  }
  for (let i = 0; i + 1 < gs.length; i++) for (const mv of [[[gs[i], [100, 0]], [gs[i + 1], [100, 0]]], [[gs[i], [0, 200]], [gs[i + 1], [50, 0]]], [[gs[i], [100, 0]], [gs[i + 1], [-100, 0]]]]) rec(sc.name, 'moveJoined', [mv], tryit(() => S.moveJoined(walls, new Map(mv))));
}
fs.writeFileSync(path.join(out, 'wall_square_oracle.json'), JSON.stringify({ scenes, cases }));
console.log('bytes', fs.statSync(path.join(out, 'wall_square_oracle.json')).size, 'cases', cases.length, 'threw', cases.filter((c) => c[3].threw).length);
