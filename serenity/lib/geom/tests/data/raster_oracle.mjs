// Oracle for raster/trace.js (+ label, outlines): run the 0.17.0 JS on synthetic bitmaps and write a line-based text file.
// usage: JSAPP=<folder holding the 0.17.0 app/> node raster_oracle.mjs > raster_oracle.txt   (default: ../apps-src/modelcraft-0.17.0)
import { pathToFileURL } from 'node:url';
import path from 'node:path';
const app = process.env.JSAPP || 'modelcraft-0.17.0';
const dir = path.resolve(app, 'app/raster');
const T = await import(pathToFileURL(path.join(dir, 'trace.js')).href);
const I = await import(pathToFileURL(path.join(dir, 'image.js')).href);

let seed = 12345;
const rnd = () => { seed = (Math.imul(seed, 1103515245) + 12345) & 0x7fffffff; return seed / 0x7fffffff; };
const mk = (w, h) => ({ w, h, data: new Uint8Array(w * h) });
const dot = (b, x, y) => { if (x >= 0 && y >= 0 && x < b.w && y < b.h) b.data[y * b.w + x] = 1; };
const disc = (b, cx, cy, r) => { for (let y = Math.floor(cy - r); y <= Math.ceil(cy + r); y++) for (let x = Math.floor(cx - r); x <= Math.ceil(cx + r); x++) if ((x - cx) ** 2 + (y - cy) ** 2 <= r * r) dot(b, x, y); };
const line = (b, x0, y0, x1, y1, t = 1) => { const n = Math.ceil(Math.hypot(x1 - x0, y1 - y0) * 2) + 1; for (let i = 0; i <= n; i++) disc(b, x0 + (x1 - x0) * i / n, y0 + (y1 - y0) * i / n, t / 2); };
const arc = (b, cx, cy, r, a0, a1, t = 1) => { const n = Math.ceil(r * Math.abs(a1 - a0) * 2) + 2; for (let i = 0; i <= n; i++) { const a = a0 + (a1 - a0) * i / n; disc(b, cx + r * Math.cos(a), cy + r * Math.sin(a), t / 2); } };
const rect = (b, x0, y0, x1, y1, t = 1) => { line(b, x0, y0, x1, y0, t); line(b, x1, y0, x1, y1, t); line(b, x1, y1, x0, y1, t); line(b, x0, y1, x0, y0, t); };
const fill = (b, x0, y0, x1, y1) => { for (let y = y0; y < y1; y++) for (let x = x0; x < x1; x++) dot(b, x, y); };

const cases = [];
const add = (name, b, o) => cases.push({ name, b, o });
{ const b = mk(120, 90); rect(b, 10, 10, 100, 70, 3); add('rect', b, {}); }
{ const b = mk(120, 90); rect(b, 10.5, 10.5, 100, 70, 2); line(b, 10, 10, 100, 70, 2); line(b, 100, 10, 10, 70, 2); add('rect-x', b, {}); }
{ const b = mk(120, 120); arc(b, 60, 60, 40, 0, 2 * Math.PI, 3); add('circle', b, {}); add('circle-noarcs', b, { arcs: false }); }
{ const b = mk(120, 120); arc(b, 60, 70, 40, 3.4, 5.9, 2); add('arc', b, { tol: 1 }); }
{ const b = mk(160, 100); line(b, 10, 10, 150, 20, 2); line(b, 10, 30, 150, 31, 1); line(b, 20, 40, 21, 95, 2); line(b, 40, 95, 120, 50, 3); add('lines', b, {}); add('lines-tol3', b, { tol: 3, minLen: 20 }); }
{ const b = mk(140, 100); for (let i = 0; i < 12; i++) line(b, 20 + i * 4, 20, 50 + i * 4, 70, 1); rect(b, 5, 5, 130, 90, 2); add('hatch', b, {}); add('hatch-off', b, { hatch: false }); }
{ const b = mk(140, 100); rect(b, 5, 5, 130, 90, 2); for (let i = 0; i < 6; i++) { fill(b, 20 + i * 9, 30, 25 + i * 9, 40); } disc(b, 100, 50, 2); add('text', b, {}); add('text-big', b, { textMax: 4 }); }
{ const b = mk(100, 80); rect(b, 8, 8, 90, 60, 1); line(b, 8, 34, 90, 34, 1); line(b, 50, 8, 50, 60, 1); arc(b, 30, 45, 10, 0, 6.2, 1); add('thin', b, {}); }
{ const b = mk(120, 90); rect(b, 10, 10, 100, 70, 2); for (let i = 0; i < 160; i++) { dot(b, Math.floor(rnd() * 120), Math.floor(rnd() * 90)); } add('noise', b, { tol: 2 }); }
{ const b = mk(120, 90); rect(b, 10, 10, 100, 70, 2); add('win', b, { win: [5, 5, 60, 50] }); add('win-bad', b, { win: [5, 5, 6, 6] }); }
{ const b = mk(100, 100); line(b, 10, 10, 90, 90, 2); line(b, 10, 90, 90, 10, 2); line(b, 10, 50, 90, 50, 2); line(b, 50, 10, 50, 90, 2); add('star', b, { spur: 6, joinGap: 6 }); }
{ const b = mk(100, 100); add('empty', b, {}); }
{ const b = mk(110, 110); rect(b, 5, 5, 100, 100, 2); rect(b, 20, 20, 60, 60, 2); line(b, 20, 20, 60, 60, 2); arc(b, 80, 80, 12, 0, 6.28, 2); fill(b, 70, 15, 90, 30); add('mixed', b, {}); }

const f = (x) => String(x);
const out = [];
for (const c of cases) {
  out.push(`case ${c.name}`);
  out.push(`bm ${c.b.w} ${c.b.h}`);
  for (let y = 0; y < c.b.h; y++) out.push('r ' + Array.from(c.b.data.subarray(y * c.b.w, (y + 1) * c.b.w)).join(''));
  out.push('opts ' + JSON.stringify(c.o));
  let r;
  try { r = T.trace(c.b, c.o); } catch (e) { out.push('err ' + e.message); r = null; }
  if (r) {
    for (const l of r.lines) out.push(`L ${f(l.x1)} ${f(l.y1)} ${f(l.x2)} ${f(l.y2)}`);
    for (const a of r.arcs) out.push(`A ${[a.cx, a.cy, a.r, a.a0, a.a1, a.sx, a.sy, a.ex, a.ey].map(f).join(' ')}`);
    for (const t of r.left.text) out.push(`T ${[t.x0, t.y0, t.x1, t.y1, t.n].map(f).join(' ')}`);
    for (const t of r.left.hatch) out.push(`H ${[t.x0, t.y0, t.x1, t.y1, t.n].map(f).join(' ')}`);
    const p = r.report;
    out.push(`R ${[...p.win, p.tolPx, p.ink, p.skeleton, p.chains, p.spurs, p.lines, p.arcs, p.textPieces, p.textPixels, p.hatchGroups, p.hatchLines, p.merged].map(f).join(' ')}`);
  }
  const lab = I.label(c.b);
  out.push(`B ${lab}`);
  for (const o of [{ minArea: 1, tol: 0 }, { minArea: 5, tol: 1.5, max: 3 }, {}]) {
    const os = T.outlines(c.b, o);
    out.push(`O ${JSON.stringify(o)} ${os.length}`);
    for (const q of os) out.push(`P ${q.area} ${q.edge ? 1 : 0} ${q.box.join(' ')} ${q.points.length} ${q.points.map((p) => p.map(f).join(' ')).join(' ')}`);
  }
}
console.log(out.join('\n'));
