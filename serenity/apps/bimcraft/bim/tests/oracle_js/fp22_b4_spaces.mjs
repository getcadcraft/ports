// Node oracle for spaces-geom.js (BimCraft 0.17.0): the functions the crate lacked. Writes data/fp22_b4_spaces_oracle.json:
//   node tests/oracle_js/fp22_b4_spaces.mjs tests/data <bimcraft-0.17.0 release folder>
import { imp, run, save } from '../fp22_b2_lib.mjs';
const S = await imp('spaces-geom.js');
const sq = [[0, 0], [100, 0], [100, 100], [0, 100]], big = [[-50, -50], [200, -50], [200, 200], [-50, 200]], tri = [[0, 0], [100, 0], [50, 90]], L = [[0, 0], [200, 0], [200, 100], [100, 100], [100, 200], [0, 200]], bow = [[0, 0], [100, 100], [100, 0], [0, 100]], cw = [...sq].reverse();
const polys = { sq, big, tri, L, bow, cw, shifted: sq.map(([x, y]) => [x + 60, y + 60]), far: sq.map(([x, y]) => [x + 500, y]), edge: [[0, 0], [50, 0], [50, 50], [0, 50]], two: [[0, 0], [1, 1]], none: [], line: [[0, 0], [10, 0], [20, 0]] };
for (const [n, p] of Object.entries(polys)) { run('absArea', [n], (k) => S.absArea(polys[k])); run('polyPerimeter', [n], (k) => S.polyPerimeter(polys[k])); }
for (const q of [[50, 50], [0, 0], [100, 50], [150, 150], [-1, 5], [75, 120], [100, 100], [50, 100], [150, 50]]) for (const n of ['sq', 'L', 'tri', 'bow', 'cw']) run('inPoly', [q, n], (a, k) => S.inPoly(a, polys[k]));
for (const o of ['sq', 'big', 'L', 'tri', 'bow', 'shifted', 'edge']) for (const i of ['sq', 'big', 'L', 'tri', 'shifted', 'edge', 'far', 'bow']) run('polyInside', [o, i], (a, b) => S.polyInside(polys[a], polys[b]));
// xAt is not exported: its line is taken from the source text
import fs from 'node:fs'; import path from 'node:path'; import { APP } from '../fp22_b2_lib.mjs';
const xAt = new Function(fs.readFileSync(path.join(APP, 'spaces-geom.js'), 'utf8').split('\n').find((l) => l.startsWith('const xAt')) + '; return xAt;')();
for (const [e, y] of [[[[0, 0], [10, 20]], 10], [[[5, 5], [5, 15]], 7], [[[0, 10], [10, 0]], 2.5], [[[0, 0], [10, 0]], 0], [[[1, 2], [3, 8]], -4]]) run('xAt', [e, y], xAt);
for (const [a0, a1, b0, b1] of [[0, 10, 5, 20], [0, 10, 9, 20], [0, 10, 10, 20], [0, 10, 9.5, 20], [0, 10, 11, 20], [5, 6, 0, 100], [0, 0, 0, 0], [3, 1, 0, 10], [0, 10, 8.9, 9]]) run('zOverlap', [a0, a1, b0, b1], S.zOverlap);
// cleanTagLines / tagLines depend on tag-style.js's validRoomFormula, which needs the formula engine: here it is read through the JS module itself
const T = await imp('tag-style.js');
for (const v of ['area', 'size', 'both', 'none', 'f:[Area] * 2', 'f:', 'f:garbage((', 'x', '', null, undefined, 5, ['area'], 'f:' + 'x'.repeat(600)]) run('cleanTagLines', [v === undefined ? null : v], (x) => S.cleanTagLines(x === null ? undefined : x));
const targets = { full: { number: '101', name: 'Lobby' }, spaced: { number: ' 7 ', name: '  ' }, num: { number: 12, name: null }, none: {}, nul: null, un: undefined };
for (const [tn, t] of Object.entries(targets)) for (const second of ['area', 'size', 'both', 'none', 'f:[Area]', 'bogus', null]) for (const [area, size, formula] of [['24 m²', '6 × 4 m', '48'], ['', ' ', ''], ['a', 'b', 'c']]) run('tagLines', [tn, second, area, size, formula], (n, s, a, z, f) => S.tagLines(targets[n], { area: a, size: z, second: s === null ? undefined : s, formula: f }));
run('tagLines', ['full', 'default'], () => S.tagLines(targets.full));
run('tagLines', ['full', 'empty'], () => S.tagLines(targets.full, {}));
for (const lines of [[], ['a'], ['a', 'bbbb'], ['x'.repeat(30), 'y', 'z'], ['日本語']]) for (const [ph, sc] of [[undefined, undefined], [2.5, 100], [3, 50], [0, 0], [-1, -1], ['4', '25'], [0.05, 0.5], [2.5, 1e6], [NaN, NaN], [null, null], [100, 1], [2.5, 100000], [1, 100001]]) run('tagSize', [lines, ph === undefined ? null : ph, sc === undefined ? null : sc], (l, a, b) => S.tagSize(l, a === null ? undefined : a, b === null ? undefined : b));
// groups
const members = [
  { kind: 'wall', a: [100, 200], b: [1100, 200], t: 200, height: 2700.123456, guid: 'g1', id: 5, storey: 's', opening: 'o', openings: [{ guid: 'x', at: 500.55555, w: 900, h: 2100.00004, id: 7, typeKey: 'door' }] },
  { kind: 'floor', points: [[100, 100], [900, 100], [900, 700], [100, 700]], thickness: 150, extra: null, none: undefined },
  { kind: 'column', at: [500.00004, 300.99999], w: 300, d: 300, rot: -0.00001 },
  { kind: 'column', at: [500, 300], w: 300, d: 300.04, rot: 0 },
  { kind: 'misc', n: 1.5, s: 'text', b: true, arr: [1, 2], obj: { z: 1 }, '10': 'ten', '2': 'two' },
];
const mem = { all: members, none: [], wall: [members[0]], bad1: [null], badPoints: [{ points: 5 }], badOpenings: [{ openings: 'x' }], nullOpening: [{ openings: [null] }], strOpening: [{ openings: ['ab'] }], numOpening: [{ openings: [5] }] };
for (const [n] of Object.entries(mem)) for (const o of [[0, 0], [100, 200], [0.00005, -0.00005], [1e6, 1e6]]) run('groupContent', [n, o], (k, org) => S.groupContent(mem[k], org));
run('groupContent', ['all', 'default'], () => S.groupContent(members));
const gc = (m, o) => S.groupContent(m, o);
const A = gc(members, [0, 0]), B = gc(members.map((m) => S.shiftMember(m, 1000, -500)), [1000, -500]);
const sets = { A, B, rev: [...A].reverse(), short: A.slice(1), nudged: A.map((m) => (m.w ? { ...m, w: m.w + 0.04 } : m)), off: A.map((m) => (m.w ? { ...m, w: m.w + 0.06 } : m)), nums: [[1, 2, 3]], nums2: [[1, 2, 3.04]], nums3: [[3, 2, 1]], objs: [{ a: [{ x: 1 }, { x: 2 }] }], objs2: [{ a: [{ x: 2 }, { x: 1 }] }], objs3: [{ a: [{ x: 2 }, { x: 1.2 }] }], mixed: [{ a: 1 }, 'x', null, [1]], mixed2: [null, [1], 'x', { a: 1 }], nul: [null], nul2: [null], keys: [{ a: 1, b: 2 }], keys2: [{ b: 2, a: 1 }], keys3: [{ a: 1 }], keys4: [{ a: 1, c: 2 }], str: ['a'], str2: ['a'], str3: ['b'], bools: [true], bools2: [false], arrobj: [[{ x: 1 }]], arrobj2: [[{ x: 1.01 }]], empty: [[]], empty2: [[]], emptyobj: [{}], emptyobj2: [{}] };
const rt = (x) => JSON.parse(JSON.stringify(x));   // what a JSON file keeps of the values (NaN becomes null)
for (const k of Object.keys(sets)) sets[k] = rt(sets[k]);
const names = Object.keys(sets);
for (const a of names) for (const b of names) for (const tol of [undefined, 0.05, 0, 1]) run('sameContent', [a, b, tol === undefined ? null : tol], (x, y, t) => S.sameContent(sets[x], sets[y], t === null ? undefined : t));
run('sameContent', ['notarray'], () => S.sameContent({}, []));
run('sameContent', ['notarray2'], () => S.sameContent([], 'x'));
for (const [i, m] of members.entries()) for (const [dx, dy] of [[0, 0], [10, -20], [0.1, 0.2], [1e6, -1e6]]) run('shiftMember', [i, dx, dy], (k, a, b) => S.shiftMember(members[k], a, b));
for (const m of [{}, { a: [1, 2] }, { a: null, b: [3, 4] }, { at: 0 }, { points: [] }, { points: [[1, 2], [3]] }, { points: 5 }, { points: 'abc' }, { a: 'x' }, { a: 'xy' }, { b: ['3', '4'] }, { at: [null, true] }, { a: [[1, 2], {}] }, { a: [[], 'q'] }, { a: [-0.5, 'z'] }, { a: 7 }, { a: {} }, { at: true }, null]) run('shiftMember', [m, 5, 6], (k, a, b) => S.shiftMember(k, a, b));
const candidates = ['f:[Area] * 2', 'f:[Area]', 'f:', 'f:garbage((', 'f:[Name]', 'f:1+1', 'f:' + 'x'.repeat(600), 'x'];
const validFormulas = candidates.filter((c) => T.validRoomFormula(c));
save('fp22_b4_spaces_oracle.json', { validFormulas, polys, mem: { ...mem }, sets, members });
