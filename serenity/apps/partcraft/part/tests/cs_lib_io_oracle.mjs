// Oracle for cs-lib-io.js (0.17.0): writeCsv, writeStl, modelFromMesh, vendorUrl / setVendorUrls, memoryFs, writeBytes, cleanName.
//   node tests/cs_lib_io_oracle.mjs <app dir> tests/data/cs_lib_io_oracle.json
import { setup, withExports } from './fp19b/common.mjs';
const S = await setup(process.argv);
const { run, imp, appDir } = S;
const IO = await withExports(appDir, 'cs-lib-io.js', ['cleanName']);
const L = await imp('cs-lib-linalg.js');
const M = await imp('cs-lib-mesh.js');
const dec = new TextDecoder();
const bytesOf = (u) => Array.from(u);
// writeCsv
const tensors = [
  [1, 1, [3]], [2, 2, [1, 2, 3, 4]], [2, 3, [1, 2, 3, 4, 5, 6]], [3, 1, [NaN, Infinity, -Infinity]], [1, 3, [0.1, 1e21, -0]], [2, 2, [1e-7, 123456789.123, 5e-324, 1.7976931348623157e308]], [0, 0, []], [0, 3, []], [2, 0, []],
];
const headerSets = [null, [], ['a', 'b', 'c'], ['x,y', 'q"r', '=SUM(A1)', '+1', '-2', '@u', '\tT', '\rR', 'line\nbreak', ''], [' padded ', 'ü', '=', '"']];
for (const [n, m, data] of tensors) for (const h of headerSets) {
  run('writeCsv', { n, m, data, headers: h }, () => bytesOf(IO.writeCsv(L.mat(n, m, Float64Array.from(data)), h)));
}
// writeStl
const cube = { nodes: [0, 0, 0, 1, 0, 0, 1, 1, 0, 0, 1, 0, 0, 0, 1, 1, 0, 1, 1, 1, 1, 0, 1, 1], elems: [0, 2, 1, 0, 3, 2, 4, 5, 6, 4, 6, 7, 0, 1, 5, 0, 5, 4, 1, 2, 6, 1, 6, 5, 2, 3, 7, 2, 7, 6, 3, 0, 4, 3, 4, 7] };
const meshes = [
  ['cube', cube], ['one', { nodes: [0, 0, 0, 2, 0, 0, 0, 3, 0], elems: [0, 1, 2] }], ['degenerate', { nodes: [0, 0, 0, 1, 1, 1, 2, 2, 2], elems: [0, 1, 2] }], ['empty', { nodes: [], elems: [] }],
  ['nan', { nodes: [NaN, 0, 0, 1, 0, 0, 0, 1, 0], elems: [0, 1, 2] }], ['big', { nodes: [0, 0, 0, 1e30, 0, 0, 0, 1e-30, 0.1], elems: [0, 1, 2] }], ['inf', { nodes: [0, 0, 0, Infinity, 0, 0, 0, 1, 0], elems: [0, 1, 2] }],
];
const names = [undefined, 'part', 'x'.repeat(100), 'x'.repeat(69), 'x'.repeat(68), '', 'üñí'];
for (const [label, m] of meshes) for (const name of names) {
  const mesh = M.meshValue('tri', Float64Array.from(m.nodes), Int32Array.from(m.elems));
  run('writeStl', { label, mesh: m, name }, () => bytesOf(name === undefined ? IO.writeStl(mesh) : IO.writeStl(mesh, name)));
}
// modelFromMesh
const mm = (m, o) => { const r = IO.modelFromMesh(m, o); return { t: r.t, source: r.source, ref: r.ref, nodes: Array.from(r.mesh.nodes), elems: Array.from(r.mesh.elems), triFace: r.mesh.triFace ? Array.from(r.mesh.triFace) : null, faces: r.mesh.faces ?? null }; };
const mcases = [
  [{ positions: [0, 0, 0, 1, 0, 0, 0, 1, 0], indices: [0, 1, 2] }, undefined], [{ positions: [0, 0, 0, 1, 0, 0, 0, 1, 0], indices: [0, 1, 2], triFace: [4] }, { source: 'part', ref: 'f1', faces: [{ id: 1 }] }],
  [{ positions: [0, 0, 0, 1, 0, 0, 0, 1, 0], indices: [0, 1, 2], triFace: [4, 5] }, { faces: 'no' }], [{ positions: [0, 0, 0, 1, 0, 0, 0, 1, 0], indices: [0, 1, 3] }, undefined], [{ positions: [0, 0, 0, 1, 0, 0, 0, 1, 0], indices: [0, 1, -1] }, undefined],
  [{ positions: [0, 0, 0, 1, 0, 0, 0, 1, 0], indices: [0, 1, 2.9] }, undefined], [{ positions: [0, 0, 0, 1, 0, 0, 0, 1, 0], indices: [0, 1, NaN] }, undefined], [{ positions: [0, 0, 0, 1, 0, 0, 0, 1, 0], indices: [4294967296, 1, 2] }, undefined],
  [{ positions: [0, 0, 0, 1, 0, 0, 0, 1], indices: [0, 1, 2] }, undefined], [{ positions: [0, 0, 0, 1, 0, 0, 0, 1], indices: [0, 1, 1] }, undefined], [{ positions: [], indices: [] }, undefined], [{ positions: [0, 0, 0, 1, 0, 0, 0, 1, 0], indices: [0, 1, 2], triFace: [1.9] }, { ref: 'r'.repeat(300) }], [{ positions: [0, 0, 0, 1, 0, 0, 0, 1, 0], indices: [0, 1, 2], triFace: [-5] }, { ref: 42, source: 'x' }],
  [{ positions: [0, 0, 0, 1, 0, 0, 0, 1, 0], indices: [0, 1, 2] }, { faces: [] }],
];
for (const [m, o] of mcases) run('modelFromMesh', { m, o: o ?? null }, () => { try { return mm(m, o); } catch (e) { return { error: e.message }; } });
// cleanName
for (const n of ['a.csv', ' b.stl ', '', '   ', 'x'.repeat(255), 'x'.repeat(256), 'a\0b', 5, null, '\u00a0z\u00a0', 'üñí'.repeat(100), '😀'.repeat(128), '😀'.repeat(127)]) run('cleanName', n, () => { try { return IO.cleanName(n); } catch (e) { return { error: e.message }; } });
// vendorUrl: the base is this module's own URL in node, so only keys + overrides are compared (url relative to the app dir)
const rel = (u) => String(u).replace(appDir.href, 'APP/');
for (const key of ['h5wasm', 'manifold', 'typescript', 'typescriptLib', 'wasmoonJs', 'wasmoonWasm', 'cpythonWasm', 'cpythonStdlib', 'nope']) run('vendorUrl', { key, over: null }, () => { const v = IO.vendorUrl(key); return { url: rel(v.url), path: rel(v.path) }; });
IO.setVendorUrls({ h5wasm: '/x/h5.js', manifold: 5, nope: 'zzz', typescript: '', wasmoonJs: 'https://h/w.js' });
for (const key of ['h5wasm', 'manifold', 'typescript', 'wasmoonJs', 'nope']) run('vendorUrl', { key, over: { h5wasm: '/x/h5.js', manifold: 5, nope: 'zzz', typescript: '', wasmoonJs: 'https://h/w.js' } }, () => { const v = IO.vendorUrl(key); return { url: rel(v.url), path: rel(v.path) }; });
// memoryFs / writeBytes
run('memoryFs', null, () => {
  const w = []; const fs = IO.memoryFs({ onWrite: (n, b, m) => w.push([n, Array.from(b), m ?? null]) });
  const out = [];
  const t = (f) => { try { out.push({ ok: f() ?? null }); } catch (e) { out.push({ error: e.message }); } };
  t(() => fs.put(' a.txt ', new Uint8Array([1, 2]))); t(() => fs.put('', new Uint8Array([1]))); t(() => Array.from(fs.readFile('a.txt'))); t(() => fs.readFile('nope')); t(() => fs.readFile('x\0'));
  t(() => fs.writeFile('b.csv', new Uint8Array([9]), 'text/csv')); t(() => fs.writeFile('a.txt', new Uint8Array([7]))); t(() => fs.listFiles()); t(() => Array.from(fs.readFile('a.txt')));
  return { out, w };
});
S.save();
