// Node oracle for reblend.js (0.17.0): reblendProblem, isChamfer, readReblend and usesReblend. (blendAt / blendBesideEdge run defeature.js.)
// A message is its language key under node (no catalog), so the Rust test compares with t(key, { name }).
//   node tests/oracle_js/reblend.mjs <partcraft-0.17.0>/app > tests/data/reblend_oracle.json
import { pathToFileURL } from "node:url";
import path from "node:path";
const appDir = path.resolve(process.argv[2] || ".");
const imp = (f) => import(pathToFileURL(path.join(appDir, f)).href);
const jn = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === "number" && !Number.isFinite(x) ? (Number.isNaN(x) ? "NaN" : x > 0 ? "Inf" : "-Inf") : ArrayBuffer.isView(x) ? Array.from(x) : x === undefined ? null : x)));
const tryit = (f) => { try { return { r: jn(f()) }; } catch (e) { return { threw: String(e.message) }; } };
const R = await imp('reblend.js'), B = await imp('brep.js');
const out = { max: R.MAX_REBLEND_FACES, base: R.REBLEND_BASE, problem: [], chamfer: [], read: [], uses: [] };
for (const f of [{ kind: '', size: 0 }, { kind: 'fillet', size: 2 }, { kind: 'chamfer', size: 1e5 }, { kind: 'chamfer', size: 1e5 + 1 }, { kind: 'x', size: 1 }, { kind: 'fillet', size: -1 }, { kind: 'fillet', size: '2' }, { kind: 'fillet' }, { size: 1 }, { kind: null, size: 1 }, { kind: 'fillet', size: NaN }, { kind: 'fillet', size: Infinity }]) out.problem.push({ f: jn(f), nan: Number.isNaN(f.size), r: tryit(() => R.reblendProblem(f)) });
const P = (n, nA, nB, width, widthA, widthB) => ({ n, nA, nB, width, widthA, widthB });
const names = [undefined, null, '', 'f1.face', 'f3.bevel', 'f3.bevel:1', 'f3.bevelx', 'a.bevel:b', 'f1.face.bevel', 'f1.face.bevels', 'x.bevel:', 'bevel', '.bevel', 12];
const probes = [P([0.7, 0.7, 0], [1, 0, 0], [0, 1, 0], 1, 5, 5), P([0.7, 0.7, 0], [1, 0, 0], [0, 1, 0], 5, 5, 5), P([0.7, 0.7, 0], [1, 0, 0], [0, 1, 0], 4.999999, 5, 5), P([0.1, 0.99, 0], [1, 0, 0], [0, 1, 0], 1, 5, 5), P([0.7, 0.7, 0], [1, 0, 0], [0, 1, 0], 1, 5, 0.5), P([0.7, 0.7, 0], [1, 0, 0], [0, 1, 0], 0.5, 5, 0.5), P(null, [1, 0, 0], [0, 1, 0], 1, 5, 5), P(undefined, [1, 0, 0], [0, 1, 0], 1, 5, 5), P([0.7, 0.7, 0], [0.1, 0, 0], [0, 1, 0], 1, 5, 5), P([0.7, 0.7, 0], [1, 0, 0], [0, 0.15, 0], 1, 5, 5), P([0.7, 0.7, 0], [1, 0, 0], [0, 0.1500001, 0], 1, 5, 5)];
for (const p of probes) for (const name of names) out.chamfer.push({ p: jn(p), name: name ?? null, undef: name === undefined, r: tryit(() => R.isChamfer(p, name)) });
const ids = new Set(['f1', 'f2', 'f3']);
const c = { ids, goodName: (n) => typeof n === 'string' && n.length <= 400 && /^f\d{1,16}\.[a-z]+(:[A-Za-z0-9_:-]{1,40})?([@~]f\d{1,16}(#(\d{1,4}|m))?){0,24}$/.test(n), nameFeatures: B.nameFeatures };
const face = (n, at) => ({ name: n, ...(at ? { at } : {}) });
const many = Array.from({ length: 65 }, () => face('f1.face'));
const reads = [{ faces: [], kind: '', size: 0 }, { faces: [face('f1.face', [1, 2, 3])], kind: 'fillet', size: 2 }, { faces: [face('f1.face'), face('f2.cyl')], kind: 'chamfer', size: 1.5 }, { faces: [face('f1.face')] }, { faces: [face('f1.face')], kind: null, size: null }, { faces: many.slice(0, 64), kind: '', size: 0 }, { faces: many, kind: '', size: 0 }, { faces: [face('f9.face')], kind: '', size: 0 }, { faces: [face('zz')], kind: '', size: 0 }, { faces: [null], kind: '', size: 0 }, { faces: [face('f1.face', [1, 2])] }, { faces: [face('f1.face', [1e9, -1e9, 0])] }, { faces: [face('f1.face', [1e9 + 1, 0, 0])] }, { faces: [face('f1.face', ['1', 2, 3])] }, { faces: [{ name: 'f1.face', at: null }] }, { faces: [face('f1.face')], kind: 'x', size: 1 }, { faces: [face('f1.face')], kind: 'fillet', size: -1 }, { faces: 'f1.face' }, {}, { faces: [face('f1.face@f2#3~f3')], kind: 'fillet', size: 1 }, { faces: [{ name: 'f1.face', at: [0, 0, 0], extra: 1 }], size: 3 }];
for (const f of reads) { const g = { id: 'f5', type: 'reblend', name: 'Reblend 1', faces: [], kind: '', size: 0 }; out.read.push({ f, r: tryit(() => { R.readReblend(f, g, c); return g; }) }); }
for (const part of [{ features: [] }, { features: [{ type: 'reblend' }] }, { features: [{ type: 'extrude' }] }]) out.uses.push({ part, r: tryit(() => R.usesReblend(part)) });
console.log(JSON.stringify(out));
