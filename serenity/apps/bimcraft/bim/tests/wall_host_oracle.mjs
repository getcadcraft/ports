// The Node oracle for the pure parts of wall-host.js (MW.1653, BimCraft 0.17.0): tieFrom, placeFrom, fullTie, projectOpenings, checkHost,
// faceAt, hostedOf, and what it writes into the file (writeTie, clearTie, readMark, writeMarkOn). Writes tests/data/wall_host_oracle.json.
//   node tests/wall_host_oracle.mjs <out-dir> <scratch-dir> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs'; import { pathToFileURL } from 'node:url';
import { boot, clean, quiet } from './wall_e_common.mjs';
const B = await boot(process.argv[4]);
const { imp, fixtures } = B;
const H = await imp('wall-host.js');
{
  const src = fs.readFileSync(path.join(B.APP, 'wall-host.js'), 'utf8').replace(/(from|import) '\.\/([^']+)'/g, (m, k, f) => `${k} '${pathToFileURL(path.join(B.APP, f)).href}'`) + '\nexport { fullTie, clearTie, readMark, writeMarkOn };\n';
  fs.writeFileSync(path.join(process.argv[3], '_host_priv17.mjs'), src);
}
const P = await import(pathToFileURL(path.resolve(process.argv[3], '_host_priv17.mjs')).href);
const out = process.argv[2]; fs.mkdirSync(out, { recursive: true });
const tryit = (fn) => { try { return { ok: clean(quiet(fn)) }; } catch (e) { return { threw: String(e.message) }; } };
let seed = 7; const rnd = () => { seed = (seed * 1664525 + 1013904223) >>> 0; return seed / 4294967296; };
const pick = (xs) => xs[Math.floor(rnd() * xs.length)];
const W = (guid, a, b, t = 200, more = {}) => ({ guid, a, b, t, bulge: 0, storey: 5, baseOffset: 0, height: 2700, ...more });
const host = W('H', [0, 0], [6000, 0], 300);
const walls = [
  host, W('left', [500, 400], [4000, 400]), W('right', [500, -400], [4000, -400], 100), W('rev', [4000, 300], [500, 300]), W('skew', [0, 500], [3000, 700]), W('curved', [500, 400], [4000, 400], 200, { bulge: 0.2 }),
  W('hostCurved', [0, 0], [6000, 0], 300, { bulge: 0.5 }), W('longer', [-500, 450], [7000, 450], 200), W('touch', [100, 250], [5900, 250], 200), W('inside', [100, 100], [5900, 100], 100), W('zero', [0, 0], [0, 0]),
];
const tie = (s, g, st, en, d, hostId = 'H') => ({ host: hostId, side: s, gap: g, start: st, end: en, dir: d });
const cases = { tieFrom: [], placeFrom: [], fullTie: [], project: [], check: [], face: [], hosted: [] };
for (const h of walls) for (const w of walls) cases.tieFrom.push({ host: h, wall: w, out: tryit(() => H.tieFrom(h, w)) });
const ties = [tie(1, 0, 500, 2000, 1), tie(-1, 20, 500, 2000, -1), tie(1, 0, 0, 0, 1), tie(1, 5, 3000, 3000, 1), tie(1, 5, 3000, 2990, 1), tie(-1, -50, 100, 100, -1), tie(1, 0, 10, 5990, 1)];
for (const h of [host, walls[6], walls[10]]) for (const tt of ties) for (const th of [100, 200, 0]) cases.placeFrom.push({ host: h, tie: tt, thickness: th, out: tryit(() => H.placeFrom(h, tt, th)) });
const stored = [null, { host: 'H', side: 1, gap: 20, start: 500, end: 2000, dir: 1 }, { host: 'H', side: null, gap: null, start: null, end: null, dir: 1 }, { host: 'H', side: 1, gap: 20, start: 500, end: null, dir: -1 }, { host: 'H', side: -1, gap: 0, start: 0, end: 0, dir: 1 }];
for (const s of stored) for (const h of [host, null, walls[6]]) for (const w of [walls[1], walls[2], walls[4]]) cases.fullTie.push({ stored: s, host: h, wall: w, out: tryit(() => P.fullTie(s, h, w)) });
const O = (guid, wallGuid, offset, width, sill, height, more = {}) => ({ guid, wallGuid, offset, width, sill, height, ...more });
const sourcesList = [
  [O('d', 'H', 1000, 900, 0, 2100), O('w', 'H', 2500, 1200, 900, 1200, { head: { kind: 'arch' } }), O('x', 'Z', 1000, 900, 0, 2100)],
  [O('small', 'H', 1000, 40, 0, 2100), O('low', 'H', 1000, 900, 2650, 2100), O('edge', 'H', 450, 900, 0, 2100, { head: { kind: 'flat' } }), O('edge2', 'H', 3700, 900, 0, 2100, { head: { kind: 'flat' } }), O('out', 'H', 5000, 900, 0, 2100)],
  [], [O('tall', 'H', 1000, 900, -100, 5000, { head: 'h' }), O('nohead', 'H', 1500, 900, 0, 2100, { head: null })],
];
for (const src of sourcesList) for (const w of [walls[1], walls[3], walls[2], walls[4], { ...walls[1], shape: { profile: '' } }, { ...walls[1], baseOffset: 500, height: 1000 }, walls[7]]) for (const h of [host]) {
  cases.project.push({ host: h, wall: w, sources: src, out: tryit(() => H.projectOpenings(h, w, src)) });
}
const mk = (guid, more = {}) => W(guid, [0, 0], [3000, 0], 200, more);
const chains = [
  [mk('a'), mk('b')], [mk('a'), mk('a')], [mk('a', { bulge: 0.2 }), mk('b')], [mk('a'), mk('b', { bulge: 0.2 })], [mk('a', { ts: 100 }), mk('b')], [mk('a'), mk('b', { shape: { slant: '5' } })], [mk('a'), mk('b', { shape: { slant: '' } })],
  [mk('a', { stack: { id: 's' } }), mk('b')], [mk('a'), mk('b', { stackMark: { id: 's' } })], [mk('a'), mk('b', { storey: 9 })], [mk('a'), mk('b', { hostTie: { host: 'a' } })], [mk('a'), mk('b', { hostTie: { host: 'c' } }), mk('c', { hostTie: { host: 'a' } })],
  [mk('a'), mk('b', { hostTie: { host: 'c' } }), mk('c', { hostTie: { host: 'd' } }), mk('d', { hostTie: { host: 'b' } })],
];
for (const list of chains) cases.check.push({ walls: list, wall: list[0], host: list[1], out: tryit(() => H.checkHost(list, list[0], list[1])) }), cases.check.push({ walls: list, wall: list[1], host: list[0], out: tryit(() => H.checkHost(list, list[1], list[0])) });
for (const h of [host, walls[6]]) for (const p of [[100, 100], [100, -100], [100, 0], [-5, 5], [3000, 1e-9]]) cases.face.push({ host: h, p, out: H.faceAt(h, p) });
const hw = (guid, h) => W(guid, [0, 0], [10, 0], 100, h ? { hostTie: { host: h } } : {});
for (const [list, gs] of [[[hw('a'), hw('b', 'a'), hw('c', 'b'), hw('d', 'z'), hw('e', 'a')], ['a']], [[hw('a'), hw('b', 'a'), hw('c', 'b')], ['b']], [[hw('a'), hw('b', 'a'), hw('c', 'b')], ['a', 'b']], [[hw('a'), hw('b', 'a')], []], [[hw('a'), hw('b', 'a'), hw('c', 'a'), hw('d', 'c')], ['a', 'x']]]) cases.hosted.push({ walls: list, guids: gs, out: H.hostedOf(list, gs) });
// the file: writeTie, clearTie, readMark, writeMarkOn (on the fixture's own walls)
const text = fixtures.adoptFixture();
const wallId = (key) => { const l = text.split('\n').find((x) => x.includes("IFCWALL('") && x.includes(",'" + key + "',")); return +l.slice(1, l.indexOf('=')); };
const ops = [];
const ids = [wallId('W-A'), wallId('W-B')];
for (const t of [tie(1, 20, 500.25, 2000.5, 1), tie(-1, -3.5, 0, 0, -1), tie(1, 1 / 3, 2 / 3, 1e-7, 1)]) ops.push(await B.runOp('writeTie', text, (w) => { H.writeTie(w, ids[0], t); return { ok: 1 }; }, { id: ids[0], tie: t }));
ops.push(await B.runOp('writeTie-twice', text, (w) => { H.writeTie(w, ids[0], tie(1, 20, 1, 2, 1)); H.writeTie(w, ids[0], tie(-1, 5, 3, 4, -1)); return { ok: 1 }; }, { id: ids[0], twice: true }));
ops.push(await B.runOp('clearTie', text, (w) => { P.clearTie(w, ids[0]); return { ok: 1 }; }, { id: ids[0] }));
ops.push(await B.runOp('clearTie-after-write', text, (w) => { H.writeTie(w, ids[0], tie(1, 20, 1, 2, 1)); P.clearTie(w, ids[0]); return { ok: 1 }; }, { id: ids[0], afterWrite: true }));
ops.push(await B.runOp('writeMarkOn', text, (w) => { P.writeMarkOn(w, ids[1], 'GUID-OF-SOURCE'); return { ok: 1 }; }, { id: ids[1] }));
ops.push(await B.runOp('writeMarkOn-twice', text, (w) => { P.writeMarkOn(w, ids[1], 'a'); P.writeMarkOn(w, ids[1], 'b'); return { ok: 1 }; }, { id: ids[1], twice: true }));
const reads = [];
reads.push(await B.readOp('readMark-none', text, (w) => P.readMark(w, ids[1]), { id: ids[1] }));
ops.push(await B.runOp('readMark-after', text, (w) => { P.writeMarkOn(w, ids[1], 'SRC'); return { mark: P.readMark(w, ids[1]) }; }, { id: ids[1] }));
ops.push(await B.runOp('readMark-empty', text, (w) => { P.writeMarkOn(w, ids[1], ''); return { mark: P.readMark(w, ids[1]) }; }, { id: ids[1] }));
fs.writeFileSync(path.join(out, 'wall_host_oracle.json'), JSON.stringify({ text, cases, ops, reads }));
console.log('bytes', fs.statSync(path.join(out, 'wall_host_oracle.json')).size, Object.entries(cases).map(([k, v]) => k + ':' + v.length + '/' + v.filter((c) => c.out?.threw).length).join(' '));
