// node --import ./loader.mjs dem_oracle.mjs   (APP = the 0.17.0 app folder; default ./app)
import { pathToFileURL } from 'node:url';
import { resolve } from 'node:path';
const APP = resolve(process.env.APP || './app');
const { readUsgsDem } = await import(pathToFileURL(APP + '/dem-read.js').href);
const pad = (s, n) => String(s).padStart(n);
const dform = (v) => { const e = v === 0 ? 0 : Math.floor(Math.log10(Math.abs(v))) + 1; const m = v / 10 ** e; return (m < 0 ? '-' : ' ') + Math.abs(m).toFixed(15).slice(1).padStart(17, ' ').slice(-17).replace(/^ /, '0') + 'D' + (e < 0 ? '-' : '+') + pad(String(Math.abs(e)).padStart(2, '0'), 2); };
function put(a, col, str, width) { const s = pad(str, width); for (let i = 0; i < s.length; i++) a[col - 1 + i] = s[i]; }
function header(o = {}) {
  const a = Array(1024).fill(' ');
  const name = o.name ?? 'TEST QUAD   ';
  for (let i = 0; i < name.length && i < 40; i++) a[i] = name[i];
  put(a, 145, o.level ?? 1, 6); put(a, 151, o.pattern ?? 1, 6); put(a, 157, o.system ?? 1, 6); put(a, 163, o.zone ?? 15, 6);
  put(a, 529, o.gUnit ?? 2, 6); put(a, 535, o.zUnit ?? 2, 6); put(a, 541, o.sides ?? 4, 6);
  const corners = o.corners ?? [500000, 4000000, 500000, 4000300, 500300, 4000300, 500300, 4000000];
  corners.forEach((c, i) => { const s = o.noD ? String(c).padStart(24, ' ') : (' ' + dform(c)).padStart(24, ' '); for (let k = 0; k < 24; k++) a[546 + i * 24 + k] = s[s.length - 24 + k]; });
  const lo = (' ' + dform(o.lo ?? 100)).padStart(24, ' '), hi = (' ' + dform(o.hi ?? 140)).padStart(24, ' ');
  for (let k = 0; k < 24; k++) { a[738 + k] = lo[k]; a[762 + k] = hi[k]; }
  const r = (v) => { if (v === 0) return '0.000000D+00'; const e = Math.floor(Math.log10(Math.abs(v))) + 1; return (v / 10 ** e).toFixed(6) + 'D' + (e < 0 ? '-' : '+') + String(Math.abs(e)).padStart(2, '0'); };
  const rxs = [o.rx ?? 30, o.ry ?? 30, o.rz ?? 1].map(r);
  for (let k = 0; k < 12; k++) { a[816 + k] = rxs[0][k]; a[828 + k] = rxs[1][k]; a[840 + k] = rxs[2][k]; }
  return a.join('');
}
function dem(o = {}) {
  const cols = o.cols ?? 4, nrows = o.nrows ?? 5, step = o.step ?? 30, x0 = o.x0 ?? 500000, y0 = o.y0 ?? 4000000;
  let body = '';
  for (let c = 0; c < cols; c++) {
    const yy = y0 + (o.skew ? (c % 2) * step : 0);
    const n = o.nrowsOf ? o.nrowsOf(c) : nrows;
    const vals = [];
    for (let i = 0; i < n; i++) vals.push(o.val ? o.val(c, i) : 100 + c * 3 + i * 2);
    const cut = o.cut && c === cols - 1 ? Math.max(1, n - 2) : n;
    const rec = [pad(1, 6), pad(c + 1, 6), pad(n, 6), pad(1, 6), dform(x0 + c * step), dform(yy), dform(o.datum ?? 0), dform(100), dform(140)].join(' ');
    body += rec + (o.nl === false ? ' ' : '\n') + vals.slice(0, cut).map((v) => pad(v, 6)).join('') + (o.nl === false ? ' ' : '\n');
  }
  return header(o) + (o.nl === false ? '' : '\n') + body;
}
const cases = {
  basic: dem(), nonl: dem({ nl: false }), void: dem({ val: (c, i) => (i === 2 ? -32767 : 100 + c + i) }), void99999: dem({ val: (c, i) => (c === 1 ? -99999 : 50 + i) }),
  cut: dem({ cut: true }), skew: dem({ skew: true }), ft: dem({ gUnit: 1, zUnit: 1, system: 2, zone: 0 }), geo: dem({ gUnit: 3, system: 0, zone: 0, rx: 1, ry: 1 }), other: dem({ system: 5, gUnit: 0, level: 3, pattern: 2 }),
  bigdatum: dem({ datum: 1234.5, rz: 0.1 }), norz: dem({ rz: 0 }), noD: dem({ noD: true }), one: dem({ cols: 1, nrows: 3, rx: 0 }), ry: dem({ ry: 10, rx: 20, skew: true, step: 20 }), rz2: dem({ rz: 0.5, datum: 10 }), varyrows: dem({ nrowsOf: (c) => 3 + c }),
  utm0: dem({ zone: 0 }), utm61: dem({ zone: 61 }), badlevel: dem({ level: 9 }), badz: dem({ zUnit: 7 }), badg: dem({ gUnit: 9 }), short: 'x'.repeat(100), empty: '', noprof: header(), novalues: dem({ val: () => -32767 }),
  nrowsbad: header() + '\n     1     1     0     1 0.5D+06 0.4D+07 0.0D+00 0.1D+03 0.1D+03\n', textlong: dem() + '\n   junk 1 2 3\n',
};
const out = {};
for (const [k, text] of Object.entries(cases)) {
  let r;
  try {
    const d = readUsgsDem(text);
    const z = d.z, fin = Array.from(z).filter((v) => !Number.isNaN(v));
    r = { ok: { ...d, z: undefined, zn: z.length, zfin: fin.length, zsum: fin.reduce((a, v) => a + v, 0), zfirst: z[0], zlast: z[z.length - 1], zrow0: Array.from(z.slice(0, d.width)).map((v) => (Number.isNaN(v) ? 'NaN' : v)) } };
  } catch (e) { r = { err: e.code ?? String(e) }; }
  out[k] = { text, r };
}
console.log(JSON.stringify(out));
