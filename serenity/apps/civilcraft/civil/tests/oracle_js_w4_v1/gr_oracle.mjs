// node --import ./loader.mjs gr_oracle.mjs   (APP = the 0.17.0 app folder; default ./app)
// grading.js keeps starRegion's helpers private: a copy of the module with them exported is made in a temporary folder that links to the app's files.
import { readFileSync, writeFileSync, mkdtempSync, readdirSync, symlinkSync, realpathSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
const APP = realpathSync(resolve(process.env.APP || './app'));
const tmp = mkdtempSync(join(tmpdir(), 'gx-'));
for (const f of readdirSync(APP)) if (f !== 'grading.js') symlinkSync(join(APP, f), join(tmp, f));
let src = readFileSync(join(APP, 'grading.js'), 'utf8');
for (const n of ['keepTerrainSupport', 'outsideRuns', 'nearLine']) src = src.replace(`function ${n}(`, `export function ${n}(`);
writeFileSync(join(tmp, 'grading.js'), src);
const G = await import(pathToFileURL(join(tmp, 'grading.js')).href);
const { Surface } = await import(pathToFileURL(join(APP, 'tin.js')).href).then((m) => ({ Surface: m.Surface || m.TIN || null }));
const T = await import(pathToFileURL(join(APP, 'tin.js')).href);
console.error(Object.keys(T).join(' '));
const out = { near: [], keep: [], runs: [], star: [] };
const P = (x, y, z = 0) => ({ x, y, z });
// nearLine
const line = [P(0, 0), P(10, 0), P(10, 10)];
for (const p of [P(5, 0.0005), P(5, 0.5), P(10.00005, 5), P(-1, 0), P(10, 10), P(3, 3)]) for (const tol of [1e-4, 1e-3, 1]) out.near.push({ p, tol, r: G.nearLine(p, line, tol) });
out.near.push({ p: P(1, 1), tol: 1, line: [P(0, 0)], r: G.nearLine(P(1, 1), [P(0, 0)], 1) }, { p: P(1, 0), tol: 0.1, line: [P(0, 0), P(0, 0)], r: G.nearLine(P(1, 0), [P(0, 0), P(0, 0)], 0.1) });
// keepTerrainSupport: a terrain edge crossed by overlays
const edge = { name: 'terrain', pts: [P(0, 0, 1), P(10, 0, 2), P(20, 0, 3), P(30, 0, 4), P(40, 0, 5)], terrainSupport: true };
const overlays = {
  none: [], cross: [{ pts: [P(15, -5), P(15, 5)] }], along: [{ pts: [P(10, 0.0005), P(20, 0.0005)] }], far: [{ pts: [P(0, 50), P(40, 50)] }], touch: [{ pts: [P(30, 0), P(30, 9)] }],
};
for (const [k, ov] of Object.entries(overlays)) for (const onKind of ['never', 'x30']) {
  const on = onKind === 'never' ? () => false : (p) => p.x === 30;
  out.keep.push({ k, onKind, line: edge, ov, r: G.keepTerrainSupport(edge, ov, on) });
}
out.keep.push({ k: 'one', onKind: 'never', line: { pts: [P(0, 0)] }, ov: [], r: G.keepTerrainSupport({ pts: [P(0, 0)] }, [], () => false) });
// outsideRuns
const region = [P(10, -5), P(20, -5), P(20, 5), P(10, 5)];
const inPoly = (p) => p.x >= 10 && p.x <= 20 && p.y >= -5 && p.y <= 5;
const lines = {
  through: [P(0, 0, 0), P(30, 0, 30)], miss: [P(0, 20), P(30, 20)], start_in: [P(15, 0, 1), P(30, 0, 2), P(40, 0, 3)], end_in: [P(0, 0), P(5, 0), P(15, 0)], many: [P(0, 0), P(5, 0), P(8, 0), P(12, 1), P(18, 1), P(25, 0), P(30, 0), P(35, 2)],
  inside_all: [P(12, 0), P(15, 0), P(18, 0)], zig: [P(0, 0, 0), P(25, 3, 5), P(25, 20, 9), P(0, 20, 9), P(0, -10, 2), P(30, -10, 2)], single: [P(0, 0)], diag: [P(5, 10, 0), P(25, -10, 20)],
};
for (const [k, pts] of Object.entries(lines)) out.runs.push({ k, b: { name: 'b', pts }, r: G.outsideRuns({ name: 'b', pts }, inPoly, region) });
// starRegion on small triangulated surfaces
const grid = (n, f) => { const pts = []; for (let j = 0; j < n; j++) for (let i = 0; i < n; i++) pts.push({ x: i * 10 + 1000, y: j * 10 + 2000, z: f(i, j) }); return pts; };
const surfs = { g5: grid(5, (i, j) => i + j), g4: grid(4, (i, j) => i * j), rough: grid(6, (i, j) => (i * 7 + j * 3) % 5) };
const lsets = {
  mid: [[P(1000, 2020), P(1040, 2020)]], diag: [[P(1000, 2000), P(1040, 2040)]], far: [[P(5000, 5000), P(5010, 5000)]], vertex: [[P(1020, 2020)]], two: [[P(1000, 2010), P(1040, 2010)], [P(1000, 2030), P(1040, 2030)]],
  all: [[P(1000, 2000), P(1040, 2000), P(1040, 2040), P(1000, 2040), P(1000, 2000)]], corner: [[P(1000, 2000), P(1010, 2000)]], none: [], between: [[P(1005, 2005), P(1035, 2035)]],
};
for (const [sk, pts] of Object.entries(surfs)) {
  const b = T.buildSurface({ points: pts, breaklines: [] });
  const sf = b.surface;
  const dump = { x: Array.from(sf.X), y: Array.from(sf.Y), z: Array.from(sf.Z), tris: Array.from(sf.tris), ox: sf.ox, oy: sf.oy };
  for (const [lk, ls] of Object.entries(lsets)) out.star.push({ sk, lk, s: dump, lines: ls.map((p) => ({ pts: p })), r: G.starRegion(sf, ls.map((p) => ({ pts: p }))) });
}
console.log(JSON.stringify(out));
