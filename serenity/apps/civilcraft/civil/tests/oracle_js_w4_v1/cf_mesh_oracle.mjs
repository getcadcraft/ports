// node --import ./loader.mjs cf_mesh_oracle.mjs  (APP = the 0.17.0 app folder; default ./app is a symlink in this folder)
const APP = process.env.APP || './app';
const { buildSurface } = await import(APP + '/tin.js');
const { cutFillMeshes } = await import(APP + '/cutfill-3d.js');
const { creaseNormals } = await import(APP + '/site3d.js');
const grid = (x0, y0, nx, ny, step, zf) => { const p = []; for (let i = 0; i < nx; i++) for (let j = 0; j < ny; j++) p.push({ x: x0 + i * step, y: y0 + j * step, z: zf(x0 + i * step, y0 + j * step) }); return p; };
const eg = buildSurface({ points: grid(0, 0, 5, 5, 15, (x, y) => 100 + 0.05 * x + 0.02 * y + 1.5 * Math.sin(x / 9) * Math.cos(y / 11)) }).surface;
const fg = buildSurface({ points: grid(8, 4, 4, 4, 14, (x, y) => 101 + 0.02 * x - 0.01 * y + (x > 30 ? 2 : 0)) }).surface;
const fgBig = buildSurface({ points: grid(-5, -5, 5, 5, 16, (x, y) => 101.2 + 0.03 * (x + y) * 0.1) }).surface;
const colorAt = (d) => (d >= 1e9 ? [0.5, 0.5, 0.5] : [Math.min(1, Math.max(0, d / 5)), Math.min(1, Math.max(0, -d / 5)), 0.2]);
const arr = (a) => Array.from(a);
const sm = (a) => { const v = arr(a); let sum = 0; for (const x of v) sum += x; return { n: v.length, sum, first: v.slice(0, 6), last: v.slice(-6) }; };
const pack = (m, full) => full ? { positions: arr(m.positions), normals: arr(m.normals), colors: arr(m.colors), depth: arr(m.depth), indices: arr(m.indices) } : { positions: sm(m.positions), normals: sm(m.normals), colors: sm(m.colors), depth: sm(m.depth), indices: sm(m.indices) };
const cases = [];
const run = (name, a, b, extra) => {
  const o = { origin: { x: 5, y: 7, z: 90 }, exag: extra.exag ?? 1, regions: extra.regions, colorAt: extra.nocolor ? undefined : colorAt };
  let nrm = null;
  if (extra.normals) { nrm = { eg: creaseNormals(a, o.exag), fg: creaseNormals(b, o.exag) }; o.normals = nrm; }
  const r = cutFillMeshes(a, b, o);
  const out = { name, exag: o.exag, origin: o.origin, regions: extra.regions || null, nocolor: !!extra.nocolor, normals: nrm && { eg: arr(nrm.eg).map((v) => +v.toPrecision(15)), fg: arr(nrm.fg).map((v) => +v.toPrecision(15)) }, ok: r.ok, why: r.why || null };
  if (r.ok) Object.assign(out, { pieces: r.pieces, triangles: r.triangles, cut: r.cut, fill: r.fill, full: !!extra.full, eg: pack(r.meshes.eg, extra.full), fg: pack(r.meshes.fg, extra.full) });
  cases.push(out);
};
const surfData = (s) => ({ x: arr(s.X), y: arr(s.Y), z: arr(s.Z), tris: arr(s.tris), ox: s.ox, oy: s.oy });
run('plain', eg, fg, { full: true });
run('normals-exag', eg, fg, { exag: 2.5, normals: true });
run('region-rect', eg, fg, { regions: [[{ x: 10, y: 8 }, { x: 40, y: 8 }, { x: 40, y: 40 }, { x: 10, y: 40 }]] });
run('region-two-concave', eg, fg, { regions: [[{ x: 12, y: 6 }, { x: 44, y: 6 }, { x: 44, y: 44 }, { x: 28, y: 20 }, { x: 12, y: 44 }], [{ x: 50, y: 50 }, { x: 58, y: 50 }, { x: 58, y: 58 }]], nocolor: true });
run('region-bowtie', eg, fg, { regions: [[{ x: 10, y: 10 }, { x: 40, y: 40 }, { x: 40, y: 10 }, { x: 10, y: 40 }]] });
run('region-outside', eg, fg, { regions: [[{ x: 100, y: 100 }, { x: 110, y: 100 }, { x: 110, y: 110 }]] });
run('bigger-fg', eg, fgBig, { exag: 1.5, normals: true });
run('far-apart', eg, buildSurface({ points: grid(500, 500, 3, 3, 10, () => 100) }).surface, {});
run('no-surface', eg, null, {});
const surfaces = { eg: surfData(eg), fg: surfData(fg), fgBig: surfData(fgBig), far: surfData(buildSurface({ points: grid(500, 500, 3, 3, 10, () => 100) }).surface) };
console.log(JSON.stringify({ surfaces, cases }));
