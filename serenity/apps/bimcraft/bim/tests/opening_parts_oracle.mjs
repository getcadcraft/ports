// Node oracle for opening-kinds.js, sunshade.js, projecting-window.js and opening-styles.js (pure parts) of BimCraft 0.17.0.
//   node tests/opening_parts_oracle.mjs <out-dir> <scratch-dir> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs';
import { boot, clean, quiet } from './wall_e_common.mjs';
const B = await boot(process.argv[4]);
const K = await B.imp('opening-kinds.js'), S = await B.imp('sunshade.js'), P = await B.imp('projecting-window.js'), ST = await B.imp('opening-styles.js'), T = await B.imp('opening-types.js');
const out = process.argv[2]; fs.mkdirSync(out, { recursive: true });
const tryit = (fn) => { try { return { ok: clean(quiet(fn)) }; } catch (e) { return { threw: String(e.message) }; } };
const types = [...T.DOOR_TYPES, ...T.WINDOW_TYPES, T.ROOF_WINDOW];
const raws = [undefined, null, 0, '', {}, { barsAcross: 2, barsUp: 3 }, { barsAcross: 99, barsUp: -4, barWidth: 500 }, { barsAcross: '3', barsUp: null, barWidth: '30' }, { pivot: 5 }, { pivot: 3000 }, { pivot: '400' }, { wings: 3 }, { wings: '3' }, { wings: 5 },
  { blades: 10, pitch: 50, fill: 'solid' }, { blades: 200, pitch: 5 }, { blades: null, pitch: 'x', fill: 'glass' }, { panels: 3, track: 100 }, { panels: 20, track: -5 }, { panels: null }, { track: null }, { track: 99999 }, { panels: 'a', track: 'b' }, 'abc', 5];
const kinds = [];
for (const t of types) for (const r of raws) for (const fresh of [false, true]) kinds.push({ type: t.key, raw: r ?? null, rawUndef: r === undefined, fresh, out: tryit(() => K.cleanDetail(t, r, fresh)) });
const ops = [{ width: 900, height: 2100, face: 'left', hand: 'a', kind: 'door' }, { width: 1800, height: 2400, face: 'right', hand: 'b', kind: 'door' }, { width: 600, height: 300, face: 'left', hand: 'b', kind: 'window' }, { width: 1200, height: 1500, face: 'right', hand: 'a', kind: 'window' }];
const details = [null, { blades: 7, pitch: 100, fill: 'solid' }, { blades: 0, pitch: 80, fill: 'glass' }, { pivot: 200, wings: 3, panels: 5, track: 450, barsAcross: 2, barsUp: 2, barWidth: 30 }, { wings: 4, panels: 1, track: 0 }];
const solids = [];
for (const t of types) for (const o of ops) for (const t0 of [200]) for (const d of details) {
  const op = { ...o, kind: t.kind };
  solids.push({ type: t.key, op, t: t0, detail: d, solids: tryit(() => K.kindSolids(t, op, t0, d)), symbol: tryit(() => K.kindSymbol(t, op, t0, d)), pivotAt: tryit(() => K.pivotAt(op.width, d)), blades: tryit(() => K.blades(100, 2000, d)) });
}
const parts = [{ box: [0, -50, 0, 1000, 50, 2000], style: 'glass' }, { box: [0, -50, 0, 1000, 50, 100], style: 'frame' }, { box: [100, -10, 200, 700, 10, 900], style: 'glass' }];
const bars = [];
for (const t of types) for (const d of details) bars.push({ type: t.key, detail: d, hasGlass: K.hasGlass(t), out: tryit(() => K.barSolids(parts, t, d)) });
const marks = ops.map((o) => ({ op: o, out: K.tiltTurnMarks(o) }));
fs.writeFileSync(path.join(out, 'opening_kinds_oracle.json'), JSON.stringify({ kinds, solids, bars, marks, hasGlassNone: K.hasGlass(null) }));
// sunshade
const shRaws = [null, { kind: 'none' }, { kind: 'canopy' }, { kind: 'canopy', projection: 800, thickness: 0, above: 20000, past: '50' }, { kind: 'canopy', imperial: true }, { kind: 'fins', count: 5, depth: 300, thickness: 30 }, { kind: 'fins', count: 1 }, { kind: 'fins', count: 60, imperial: true }, { kind: 'fins', count: '3.6' },
  { kind: 'louvres' }, { kind: 'louvres', blade: 200, spacing: 120, tilt: 30, standoff: 80, thickness: 15, latitude: 45 }, { kind: 'louvres', tilt: 70, latitude: 120 }, { kind: 'louvres', tilt: -3, latitude: 'x' }, { kind: 'louvres', imperial: true, tilt: 10 }, { kind: 'canopy', projection: '', thickness: null }];
const wins = [{ width: 1000, height: 1200, face: 'left', offset: 500 }, { width: 600, height: 2000, face: 'right', offset: 0 }, { width: 1500, height: 800, face: 'left' }];
const shades = shRaws.map((r) => ({ raw: r, clean: tryit(() => S.cleanShade(r)), per: wins.map((w) => ({ w, solids: tryit(() => S.shadeSolids(r, w, { t: 250 })), plan: tryit(() => S.shadePlan(r, w, { t: 250 })) })) }));
const sites = [{ lat: 40, lon: -105 }, { lat: -33, lon: 151 }, { lat: 0, lon: 0 }, { lat: 60, lon: 10, north: [1, 1] }, { lat: 51 }, { lat: 70, lon: 100 }];
const sun = sites.map((site) => ({ site, noon: tryit(() => S.noonSun(site)), az: [['left', [0, 0], [10, 0]], ['right', [0, 0], [0, 10]], ['left', [5, 5], [5, 5]], ['left', [0, 0], [-4, 3]]].map(([f, a, b]) => ({ f, a, b, out: tryit(() => S.wallOutAzimuth({ a, b }, f, site)) })) }));
const needs = [];
for (const r of [{ kind: 'canopy' }, { kind: 'fins' }, { kind: 'louvres', tilt: 20 }, { kind: 'bogus' }]) for (const sunp of [{ altitude: 70, azimuth: 180 }, { altitude: 30, azimuth: 90 }, { altitude: -5, azimuth: 180 }, { altitude: 45, azimuth: 200 }]) for (const waz of [0, 180, 200, 90]) needs.push({ raw: r, sun: sunp, waz, out: tryit(() => S.needed(r, { height: 1200 }, sunp, waz)), prof: tryit(() => S.profileAngle(sunp, waz)) });
fs.writeFileSync(path.join(out, 'sunshade_oracle.json'), JSON.stringify({ shades, sun, needs }));
// projecting window
const pr = [{ kind: 'box' }, { kind: 'box', out: 600, seat: 60, head: 120, over: 80, frame: 50, glass: 20 }, { kind: 'bay' }, { kind: 'bay', out: 900, angle: 60 }, { kind: 'bay', angle: 10 }, { kind: 'bay', angle: 80 }, { kind: 'bow' }, { kind: 'bow', panes: 7, out: 400 }, { kind: 'bow', panes: 2 }, { kind: 'bow', panes: 4.5 },
  { kind: 'box', out: 100 }, { kind: 'box', out: 2000 }, { kind: 'box', frame: 10 }, { kind: 'box', frame: 400 }, { kind: 'box', sill: 50, sillOut: 40 }, { kind: 'box', sill: 5 }, { kind: 'box', sillOut: 400 }, { kind: 'bay', out: 600, seatIn: 100, style: 'pstyle-a1' }, { kind: 'bay', style: 'bad' }, { kind: 'zzz' }, { kind: 'bow', out: 1400 }, { kind: 'box', seatIn: 200, sill: 60 }];
const pw = [{ width: 1500, height: 1500, face: 'left' }, { width: 900, height: 1200, face: 'right' }, { width: 400, height: 300, face: 'left' }, { width: 3000, height: 2000, face: 'left' }];
const shifts = [null, { c: -0.0005, k: 'convex' }, { c: 0.0004, k: 'hollow' }, { c: NaN, k: 'bad' }];
const mkWall = (sh, win) => (!sh ? { t: 250 } : { t: 250, faceShift: (x) => (sh.k === 'bad' && x < 0 ? NaN : sh.c * (x - win.width / 2) ** 2), innerShift: (x) => sh.c * (x - win.width / 2) ** 2 + 0.5 });
const projs = [];
for (const p of pr) for (const w of pw) for (const sh of shifts) {
  const wall = mkWall(sh, w);
  projs.push({ p, w, sh, refusal: tryit(() => P.refusal(p, w, wall)), clean: tryit(() => P.cleanProject(p, w, wall)), fit: tryit(() => P.fitProject(p, w, wall)),
    ...(sh ? {} : { foot: tryit(() => P.footprint(p, w)), facets: tryit(() => P.facets(p, w)), area: tryit(() => P.glassArea(p, w)), keep: tryit(() => P.keepFigures(p)) }),
    solids: tryit(() => P.projectSolids(p, w, wall)), plan: tryit(() => P.projectPlan(p, w, wall)) });
}
const mo = [{ kind: 'box', w: 800 }, { kind: 'bay', w: 800 }, { kind: 'bay', w: 2000, angle: 30 }, { kind: 'bow', w: 600 }].map((x) => ({ x, out: P.maxOut(x.kind, { width: x.w }, x.angle) }));
fs.writeFileSync(path.join(out, 'projecting_window_oracle.json'), JSON.stringify({ projs, mo }));
// styles
const styleRaws = [null, 5, {}, { name: 'W1', typeKey: 'win-fixed' }, { name: ' A\u0001\u0002 b  c ', type: 'door-single', width: 900, height: '2100', id: 'ostyle-x1' }, { name: 'x', typeKey: 'win-roof' }, { name: 'x', typeKey: 'win-casement', kind: 'door' }, { name: 'x', typeKey: 'win-casement', kind: 'window', sill: 300, width: 50, height: 30000 },
  { name: 'Louvre', typeKey: 'door-louvred', detail: { blades: 9 } }, { name: 'Garage', typeKey: 'door-garage', sill: 5, detail: { panels: 3 } }, { name: 'a'.repeat(100), typeKey: 'door-pivot', id: 'bad id' }, { name: 'Bars', typeKey: 'win-picture', detail: { barsAcross: 2, barsUp: 1 }, sill: '' }, { name: 'N', typeKey: 'win-fixed', kind: null }, { name: 'z', typeKey: 5, type: 'win-fixed' }];
const cs = styleRaws.map((r) => ({ raw: r, out: tryit(() => ST.cleanStyle(r)) }));
const list = [{ name: 'W3' }, { name: 'W3 (2)' }, { name: 'w4' }].map((s) => ({ name: s.name }));
const fn = ['W3', 'w3', 'X', 'W4', 'a'.repeat(70)].map((n) => ({ n, out: ST.freeName(n, [...list, { name: 'a'.repeat(54) + ' (2)' }, { name: 'a'.repeat(60) }]) }));
const good = ST.cleanStyle({ name: 'Door A', typeKey: 'door-pivot', width: 1000, detail: { pivot: 100 } }), good2 = ST.cleanStyle({ name: 'Win', typeKey: 'win-louvred', sill: 700 });
const files = [ST.styleFileText([good, good2]), ST.styleFileText([]), '', 'x'.repeat(2e6), '{bad', '[]', '{"format":"x"}', JSON.stringify({ format: ST.STYLE_FORMAT, version: 2, unit: 'mm', styles: [] }), JSON.stringify({ format: ST.STYLE_FORMAT, version: 1.5, unit: 'mm', styles: [] }), JSON.stringify({ format: ST.STYLE_FORMAT, version: 1, unit: 'in', styles: [] }),
  JSON.stringify({ format: ST.STYLE_FORMAT, version: 1, unit: 'mm', styles: 3 }), JSON.stringify({ format: ST.STYLE_FORMAT, version: 1, unit: 'mm', styles: [{ name: 'A', type: 'door-single' }, { name: 'a', type: 'door-single' }, { name: 'B', type: 'nope' }, 7, { type: 'win-fixed' }] }), JSON.stringify({ format: ST.STYLE_FORMAT, version: 1, unit: 'mm', styles: [{ name: 'B', type: 'nope' }] }), '\ufeff' + ST.styleFileText([good])]
  .map((t) => ({ text: t.length > 5000 ? null : t, big: t.length > 5000 ? t.length : 0, out: ST.parseStyleFile(t.length > 5000 ? 'x'.repeat(t.length) : t), file: t.length > 5000 ? null : undefined }));
const names = [undefined, 5, '', ' a\tb\n', '\u0000x\u009fy', 'é'.repeat(80), '😀'.repeat(40)].map((n) => ({ n: n ?? null, undef: n === undefined, out: ST.cleanName(n) }));
fs.writeFileSync(path.join(out, 'opening_styles_oracle.json'), JSON.stringify({ cs, fn, files, names, text: ST.styleFileText([good, good2]), good, good2 }));
console.log('kinds', kinds.length, solids.length, 'proj', projs.length);
