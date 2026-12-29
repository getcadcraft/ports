// node --import ./loader.mjs s3d_surf_oracle.mjs   (APP = the 0.17.0 app folder; default ./app is a symlink in this folder)
const APP = process.env.APP || './app';
const { buildSurface } = await import(APP + '/tin.js');
const S = await import(APP + '/site3d.js');
const grid = (x0, y0, nx, ny, step, zf) => { const p = []; for (let i = 0; i < nx; i++) for (let j = 0; j < ny; j++) p.push({ x: x0 + i * step, y: y0 + j * step, z: zf(x0 + i * step, y0 + j * step) }); return p; };
const mk = (pts, bl = []) => buildSurface({ points: pts, breaklines: bl }).surface;
// a surface with a flat pad, a steep slope round it and a gentle ground (creases), and a plain one
const pad = [];
for (let i = 0; i < 7; i++) for (let j = 0; j < 7; j++) { const x = i * 10, y = j * 10, inP = x >= 20 && x <= 40 && y >= 20 && y <= 40; pad.push({ x, y, z: inP ? 105 : (x >= 10 && x <= 50 && y >= 10 && y <= 50 ? 103 : 100 + 0.01 * x) }); }
const surfs = { pad: mk(pad), tilt: mk(grid(1000, 2000, 4, 4, 12, (x, y) => 50 + 0.1 * (x - 1000) - 0.05 * (y - 2000))), fg: mk(grid(8, 4, 4, 4, 14, (x, y) => 101 + 0.02 * x - 0.01 * y + (x > 30 ? 2 : 0))) };
surfs.eg = mk(grid(0, 0, 5, 5, 15, (x, y) => 100 + 0.05 * x + 0.02 * y + 1.5 * Math.sin(x / 9) * Math.cos(y / 11)));
const arr = (a) => Array.from(a);
const r12 = (a) => arr(a).map((v) => +v.toPrecision(14));
const sm = (a) => { const v = arr(a); let sum = 0; for (const x of v) sum += x; return { n: v.length, sum, first: v.slice(0, 9), last: v.slice(-9) }; };
const sd = (s) => ({ x: arr(s.X), y: arr(s.Y), z: arr(s.Z), tris: arr(s.tris), ox: s.ox, oy: s.oy });
const out = { surfaces: {}, normals: [], meshes: [], cutfill: [] };
for (const [k, s] of Object.entries(surfs)) out.surfaces[k] = sd(s);
for (const k of ['pad', 'tilt', 'fg']) for (const ex of [1, 3]) {
  const sn = S.surfaceNormals(surfs[k], ex);
  out.normals.push({ s: k, exag: ex, crease: r12(S.creaseNormals(surfs[k], ex)), crease5: r12(S.creaseNormals(surfs[k], ex, 5)), crease60: r12(S.creaseNormals(surfs[k], ex, 60)), smooth: r12(sn) });
}
const O = { x: 3, y: -4, z: 98 };
const bands = { levels: [100.5, 102, 104], colors: [[1, 0, 0], [0, 1, 0], [0, 0, 1], [1, 1, 0]] };
for (const k of ['pad', 'tilt']) for (const ex of [1, 2.5]) for (const b of [null, bands]) {
  const m = S.surfaceMesh(surfs[k], k === 'tilt' ? { x: 1000, y: 2000, z: 40 } : O, ex, b, [0.2, 0.4, 0.6]);
  out.meshes.push({ s: k, exag: ex, bands: b, O: k === 'tilt' ? { x: 1000, y: 2000, z: 40 } : O, positions: sm(m.positions), normals: sm(m.normals), colors: sm(m.colors), indices: sm(m.indices), full: k === 'pad' && ex === 1 ? { positions: arr(m.positions), normals: arr(m.normals), indices: arr(m.indices) } : null });
}
// cutFillFor / cutFillForPair on an input
const colorAt = (d) => (d >= 1e9 ? [0.5, 0.5, 0.5] : [Math.min(1, Math.max(0, d / 5)), Math.min(1, Math.max(0, -d / 5)), 0.2]);
const input = { eg: surfs.eg, fg: surfs.fg, points: [], extraSurfaces: [{ id: 'sf3', surface: surfs.pad }] };
const packM = (m) => ({ positions: sm(m.positions), normals: sm(m.normals), colors: sm(m.colors), depth: sm(m.depth), indices: sm(m.indices) });
const cf = (name, r, spec) => out.cutfill.push({ name, spec, ok: !!r, pieces: r && r.pieces, cut: r && r.cut, fill: r && r.fill, keys: r && Object.keys(r.meshes), meshes: r && Object.fromEntries(Object.entries(r.meshes).map(([k, m]) => [k, packM(m)])) });
const regs = [[{ x: 10, y: 8 }, { x: 40, y: 8 }, { x: 40, y: 40 }, { x: 10, y: 40 }]];
for (const exag of [1, 25, 0, 'x', 4]) { const spec = { regions: null, colorAt, shader: 'S' }; const r = S.cutFillFor(input, exag, spec); cf('for-' + exag, r, { exag, regions: null }); }
{ const r = S.cutFillFor(input, 2, { regions: regs, colorAt }); cf('for-regions', r, { exag: 2, regions: regs }); }
cf('for-nospec', S.cutFillFor(input, 2, null), null);
cf('for-nofg', S.cutFillFor({ ...input, fg: null }, 2, { regions: null, colorAt }), null);
for (const [b, c] of [['eg', 'fg'], ['eg', 'sf3'], ['sf3', 'fg'], ['eg', 'nope']]) { const spec = { base: b, comp: c, regions: regs, colorAt, shader: 'P' }; cf('pair-' + b + '-' + c, S.cutFillForPair(input, 1.5, spec), { base: b, comp: c, exag: 1.5, regions: regs }); }
console.log(JSON.stringify(out));
