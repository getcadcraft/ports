// CC_APP=<0.17.0 app folder> node proxy_graphics_oracle.mjs > proxy_graphics_oracle.json
// Runs app/dwg/proxy-graphics.js on proxy pictures built here record by record (every record type, trait records, pushed transforms
// with rotation / scale / mirror, clips, a head in front) and on hostile ones (short, truncated, bad counts, odd text, unknown types),
// and proxyBytesFromDxf on groups. Streams are stored as hex.
const A = process.env.CC_APP || 'cadcraft-0.17.0/app';
const R = await import(A + '/dwg/proxy-graphics.js');
const REC = R.REC;
const J = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? String(x) : x)));
const hex = (u) => Array.from(u, (b) => b.toString(16).padStart(2, '0')).join('');
class W { constructor() { this.b = []; } i(v) { const d = new DataView(new ArrayBuffer(4)); d.setInt32(0, v, true); this.b.push(...new Uint8Array(d.buffer)); return this; } u(v) { const d = new DataView(new ArrayBuffer(4)); d.setUint32(0, v, true); this.b.push(...new Uint8Array(d.buffer)); return this; } d(v) { const d = new DataView(new ArrayBuffer(8)); d.setFloat64(0, v, true); this.b.push(...new Uint8Array(d.buffer)); return this; } p(a) { a.forEach((v) => this.d(v)); return this; } raw(a) { this.b.push(...a); return this; } }
const rec = (type, f) => { const w = new W(); f && f(w); while (w.b.length % 4) w.b.push(0); const out = new W(); out.u(w.b.length + 8).u(type).raw(w.b); return out.b; };
const cat = (...recs) => Uint8Array.from(recs.flat());
const head = (body, count = 0) => { const w = new W(); w.u(body.length + 8).u(count).raw(Array.from(body)); return Uint8Array.from(w.b); };
const text = (s, wide = false) => rec(wide ? REC.TEXT2 : REC.TEXT, (w) => { w.p([1, 2, 0]).p([0, 0, 1]).p([0, 1, 0]).i(s.length); const bytes = []; for (const ch of s) { if (wide) bytes.push(ch.charCodeAt(0) & 255, ch.charCodeAt(0) >> 8); else bytes.push(ch.charCodeAt(0)); } for (let k = 0; k < (wide ? 2 : 1); k++) bytes.push(0); while (bytes.length % 4) bytes.push(0); w.raw(bytes).d(2.5).d(0.8).d(0.1); });
const M = (rot, sx, sy, tx, ty) => [Math.cos(rot) * sx, -Math.sin(rot) * sy, 0, tx, Math.sin(rot) * sx, Math.cos(rot) * sy, 0, ty, 0, 0, 1, 0, 0, 0, 0, 1];
const pts = (a) => rec(REC.POLYLINE, (w) => { w.i(a.length); a.forEach((p) => w.p(p)); });
const cases = {};
cases.circle = cat(rec(REC.CIRCLE, (w) => w.p([1, 2, 3]).d(5)));
cases.circle3 = cat(rec(REC.CIRCLE3, (w) => w.p([0, 0, 0]).p([10, 0, 0]).p([0, 10, 0])));
cases.circle3col = cat(rec(REC.CIRCLE3, (w) => w.p([0, 0, 0]).p([1, 0, 0]).p([2, 0, 0])), rec(REC.CIRCLE, (w) => w.p([0, 0, 0]).d(1)));
cases.arc = cat(rec(REC.ARC, (w) => w.p([5, 5, 0]).d(3).p([0, 0, 1]).p([1, 0, 0]).d(1.5)), rec(REC.ARC, (w) => w.p([5, 5, 0]).d(3).p([0, 0, -1]).p([0, 1, 0]).d(2)), rec(REC.ARC, (w) => w.p([0, 0, 0]).d(1).p([0, 0, 1]).p([1, 0, 0]).d(10)));
cases.arc3 = cat(rec(REC.ARC3, (w) => w.p([10, 0, 0]).p([0, 10, 0]).p([-10, 0, 0])), rec(REC.ARC3, (w) => w.p([-10, 0, 0]).p([0, 10, 0]).p([10, 0, 0])), rec(REC.ARC3, (w) => w.p([0, 0, 0]).p([1, 1, 0]).p([2, 2, 0])));
cases.polys = cat(pts([[0, 0, 0], [1, 1, 0], [2, 0, 5]]), rec(REC.FILL, (w) => w.i(1)), rec(REC.POLYGON, (w) => { w.i(3); [[0, 0, 0], [4, 0, 0], [0, 4, 0]].forEach((p) => w.p(p)); }), rec(REC.FILL, (w) => w.i(0)), rec(REC.POLYGON, (w) => { w.i(0); }));
cases.lines = cat(rec(REC.XLINE, (w) => w.p([0, 0, 0]).p([1, 1, 0])), rec(REC.RAY, (w) => w.p([5, 5, 0]).p([5, 6, 0])));
cases.text = cat(text('Hello'), text('Wide ABC', true), text(''), text('\u00e9\u00fc'));
cases.mesh = cat(rec(REC.MESH, (w) => { w.i(2).i(3); for (let r = 0; r < 2; r++) for (let c = 0; c < 3; c++) w.p([c, r, 0]); }), rec(REC.MESH, (w) => { w.i(1).i(1).p([0, 0, 0]); }));
cases.shell = cat(rec(REC.SHELL, (w) => { w.i(4); [[0, 0, 0], [1, 0, 0], [1, 1, 0], [0, 1, 0]].forEach((p) => w.p(p)); w.i(6).i(4).i(0).i(1).i(2).i(3); w.i(0); }));
cases.shell2 = cat(rec(REC.SHELL, (w) => { w.i(4); [[0, 0, 0], [1, 0, 0], [1, 1, 0], [0, 1, 0]].forEach((p) => w.p(p)); w.i(9).i(3).i(0).i(1).i(2).i(-3).i(0).i(2).i(3).i(3).i(0).i(9).i(1); }));
cases.shellBad = cat(rec(REC.SHELL, (w) => { w.i(3); [[0, 0, 0], [1, 0, 0], [1, 1, 0]].forEach((p) => w.p(p)); w.i(5).i(3).i(0).i(1).i(2).i(7); }), rec(REC.SHELL, (w) => { w.i(3); [[0, 0, 0], [1, 0, 0], [1, 1, 0]].forEach((p) => w.p(p)); w.i(8).i(3).i(0).i(1).i(2).i(9).i(0).i(1); }));
cases.traits = cat(rec(REC.COLOR, (w) => w.i(3)), rec(REC.LAYER, (w) => w.i(7)), rec(REC.LINETYPE, (w) => w.i(2)), rec(REC.LINEWEIGHT, (w) => w.i(25)), rec(REC.TRUECOLOR, (w) => w.i(-16711681)), pts([[0, 0, 0], [1, 0, 0]]), rec(REC.COLOR, (w) => w.i(5)), pts([[0, 0, 0], [2, 0, 0]]), rec(REC.EXTENTS, (w) => w.p([0, 0, 0]).p([1, 1, 1])), rec(REC.MARKER, (w) => w.i(1)), rec(REC.LTSCALE, (w) => w.d(2)), rec(REC.THICKNESS, (w) => w.d(2)));
cases.xform = cat(rec(REC.PUSH_XFORM, (w) => M(0.5, 2, 2, 10, 20).forEach((v) => w.d(v))), rec(REC.CIRCLE, (w) => w.p([1, 1, 0]).d(2)), rec(REC.ARC, (w) => w.p([1, 0, 0]).d(1).p([0, 0, 1]).p([1, 0, 0]).d(1)), text('T'), pts([[0, 0, 0], [1, 0, 0]]), rec(REC.POP_XFORM), rec(REC.POP_XFORM), rec(REC.CIRCLE, (w) => w.p([1, 1, 0]).d(2)));
cases.mirror = cat(rec(REC.PUSH_XFORM, (w) => M(0.3, 1, -1, 0, 0).forEach((v) => w.d(v))), rec(REC.ARC, (w) => w.p([1, 0, 0]).d(1).p([0, 0, 1]).p([1, 0, 0]).d(1)), rec(REC.ARC, (w) => w.p([1, 0, 0]).d(1).p([0, 0, -1]).p([1, 0, 0]).d(1)), rec(REC.ARC3, (w) => w.p([10, 0, 0]).p([0, 10, 0]).p([-10, 0, 0])));
cases.nested = cat(rec(REC.PUSH_XFORM, (w) => M(0, 2, 2, 1, 1).forEach((v) => w.d(v))), rec(REC.PUSH_XFORM, (w) => M(Math.PI / 2, 1, 1, 5, 5).forEach((v) => w.d(v))), rec(REC.CIRCLE, (w) => w.p([1, 0, 0]).d(1)), rec(REC.POP_XFORM), rec(REC.CIRCLE, (w) => w.p([1, 0, 0]).d(1)));
cases.zeroScale = cat(rec(REC.PUSH_XFORM, (w) => new Array(16).fill(0).forEach((v) => w.d(v))), rec(REC.CIRCLE, (w) => w.p([1, 0, 0]).d(1)), rec(REC.ARC, (w) => w.p([1, 0, 0]).d(1).p([0, 0, 1]).p([1, 0, 0]).d(1)));
cases.clip = cat(rec(REC.PUSH_CLIP, (w) => { w.i(3); [[0, 0, 0], [5, 0, 0], [0, 5, 0]].forEach((p) => w.p(p)); }), pts([[0, 0, 0], [1, 0, 0]]), rec(REC.PUSH_XFORM, (w) => M(0, 1, 1, 3, 3).forEach((v) => w.d(v))), rec(REC.PUSH_CLIP, (w) => { w.i(2); [[0, 0, 0], [1, 1, 0]].forEach((p) => w.p(p)); }), pts([[0, 0, 0], [1, 0, 0]]), rec(REC.POP_CLIP), rec(REC.POP_CLIP), rec(REC.POP_CLIP), pts([[0, 0, 0], [1, 0, 0]]));
cases.unknown = cat(rec(99, (w) => w.i(1)), rec(99, (w) => w.i(1)), rec(40, (w) => w.i(1)), pts([[0, 0, 0], [1, 0, 0]]));
cases.badCount = cat(rec(REC.POLYLINE, (w) => { w.i(1000); w.p([0, 0, 0]); }), rec(REC.POLYLINE, (w) => { w.i(-1); }), rec(REC.CIRCLE, (w) => w.p([0, 0, 0])), rec(REC.PUSH_CLIP, (w) => w.i(5)), rec(REC.MESH, (w) => w.i(1000).i(1000)), rec(REC.MESH, (w) => w.i(-1).i(5)), rec(REC.COLOR), rec(REC.PUSH_XFORM, (w) => w.d(1)));
cases.badText = cat(rec(REC.TEXT, (w) => { w.p([0, 0, 0]).p([0, 0, 1]).p([1, 0, 0]).i(999); }), rec(REC.TEXT, (w) => { w.p([0, 0, 0]).p([0, 0, 1]).p([1, 0, 0]).i(-3); }), rec(REC.TEXT, (w) => { w.p([0, 0, 0]).p([0, 0, 1]).p([1, 0, 0]).i(2).raw([65, 66, 0, 0]); }), text('ok'));
cases.shortHead = new Uint8Array([1, 2, 3]); cases.empty = new Uint8Array(0); cases.eight = new Uint8Array(8);
cases.lenSmall = cat([4, 0, 0, 0, 2, 0, 0, 0]); cases.lenBig = cat(pts([[0, 0, 0], [1, 0, 0]]), [200, 0, 0, 0, 2, 0, 0, 0, 1, 2]); cases.trailing = cat(pts([[0, 0, 0], [1, 0, 0]]), [1, 2, 3]);
const body = cat(rec(REC.CIRCLE, (w) => w.p([1, 2, 3]).d(5)), pts([[0, 0, 0], [1, 1, 1]]));
cases.headOk = head(body, 2); cases.headBadLen = (() => { const h = head(body, 2); h[0] ^= 1; return h; })(); cases.headNoRec = (() => { const w = new W(); w.u(16).u(0).u(4).u(0); return Uint8Array.from(w.b); })();
cases.headSmallFirst = (() => { const w = new W(); w.u(24).u(0).u(4).u(2).u(0).u(0); return Uint8Array.from(w.b); })();
cases.big = cat(...Array.from({ length: 300 }, (_, i) => rec(REC.CIRCLE, (w) => w.p([i, 0, 0]).d(1))));
cases.hostileNaN = cat(rec(REC.CIRCLE, (w) => w.p([NaN, 0, 0]).d(Infinity)), rec(REC.PUSH_XFORM, (w) => new Array(16).fill(NaN).forEach((v) => w.d(v))), rec(REC.CIRCLE, (w) => w.p([1, 0, 0]).d(1)));
cases.mixed = cat(rec(REC.COLOR, (w) => w.i(1)), rec(REC.CIRCLE, (w) => w.p([0, 0, 0]).d(1)), rec(99), pts([[0, 0, 0], [1, 1, 1]]), rec(REC.LAYER, (w) => w.i(3)), text('Mixed'), rec(REC.COLOR, (w) => w.i(2)), rec(REC.ARC, (w) => w.p([0, 0, 0]).d(2).p([0, 0, 1]).p([1, 0, 0]).d(3)));
const out = { proxies: Object.entries(cases).map(([name, b]) => ({ name, hex: hex(b), r: J(R.readProxyGraphics(b)) })) };
out.nullIn = J(R.readProxyGraphics(null));
const dx = {
  basic: [[0, 'PROXY'], [310, '0a0B'], [310, 'ff'], [93, 3], [310, 'aa']], noise: [[310, '0g1h2'], [310, ' 3 4'], [1, 'x']], none: [[1, 'a']], empty: [], nulls: [null, [310, '12'], null, [93, 1], [310, '34']], first93: [[93, 1], [310, '12']], odd: [[310, 'abc']], numstr: [['310', '7f'], [310.0, '80'], ['93', 1], [310, '99']], number: [[310, 12]], upper: [[310, 'DEADBEEF']],
};
out.dxf = Object.entries(dx).map(([name, g]) => ({ name, g: J(g), r: Array.from(R.proxyBytesFromDxf(g)) }));
out.dxf.push({ name: 'undefined', g: null, r: Array.from(R.proxyBytesFromDxf(undefined)) });
console.log(JSON.stringify(out));
