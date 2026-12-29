// node --import ./loader.mjs dw_oracle.mjs   (APP = the 0.17.0 app folder; default ./app)
import { readFileSync } from 'node:fs';
const APP = process.env.APP || './app';
const I = await import(APP + '/i18n.js');
I.init({ strings: JSON.parse(readFileSync(APP + '/lang/en.json', 'utf8')) });
const D = await import(APP + '/drawing.js');
const q = (x, y, z) => (z === undefined ? { x, y } : { x, y, z });
const zAt = (x, y) => (x > 50 ? null : 0.1 * x + 0.2 * y);
const out = { build: [], preview: [], xform: [], offset: [], conv: [], is: [] };
const kinds = ['line', 'polyline', 'arc', 'circle', 'rect', 'blob'];
const sets = [
  [], [q(0, 0)], [q(0, 0), q(10, 0)], [q(0, 0), q(0, 0)], [q(0, 0, 5), q(10, 5, 7)], [q(0, 0), q(5, 5), q(10, 0)], [q(0, 0), q(5, 0), q(10, 0)],
  [q(0, 0), q(10, 0), q(10, 10), q(0, 10)], [q(0, 0), q(10, 0), q(10, 0), q(10, 10), q(0, 0)], [q(1, 2), q(7, 9)], [q(3, 3), q(3, 9)], [q(0, 0), q(10, 10), q(20, 0), q(30, 10)],
  [q(0, 0), null, { x: 'a', y: 1 }, q(4, 1), q(8, 8)], [q(70, 0), q(80, 10), q(90, 0)], [q(0, 0), q(-4, 3), q(-10, -8)],
];
for (const k of kinds) for (const s of sets) for (const closed of [false, true]) for (const z of [null, zAt]) out.build.push({ k, s, closed, z: !!z, r: D.buildShape(k, s, { closed, zAt: z }) });
for (const k of kinds) for (const s of sets) for (const c of [null, q(2, 9), q(50, 50)]) out.preview.push({ k, s, c, r: D.previewPath(k, s, c) });
const shapes = {
  line: D.buildShape('line', [q(0, 0), q(10, 5)]), arc: D.buildShape('arc', [q(0, 0), q(5, 5), q(10, 0)]), circle: D.buildShape('circle', [q(5, 5), q(8, 9)]),
  rect: D.buildShape('rect', [q(0, 0), q(10, 6)]), poly: D.buildShape('polyline', [q(0, 0), q(10, 0), q(12, 8), q(2, 9)], { closed: true }), open: D.buildShape('polyline', [q(0, 0), q(10, 0), q(12, 8)]),
};
const feat = (name, s) => ({ id: 'f_' + name, name, ...s, shape: name === 'poly' || name === 'open' ? 'polyline' : name, use: 'design', daylight: false, construction: true, cut: 2, fill: 3 });
const F = Object.fromEntries(Object.entries(shapes).map(([k, v]) => [k, feat(k, v)]));
out.F = F;
for (const [k, f] of Object.entries(F)) {
  out.is.push([k, D.isDrawn(f)]);
  out.xform.push({ k, move: D.moveShape(f, 3.5, -2), rot: D.rotateShape(f, 1, 2, 0.7), rot2: D.rotateShape(f, 0, 0, Math.PI / 2), centre: D.centreOf(f) });
  const offs = [];
  for (const d of [0, -1, 0.5, 2, 20, NaN]) for (const side of ['left', 'right', 'out', 'in']) offs.push({ d: String(d), side, r: D.offsetShape(f, d, side) });
  out.offset.push({ k, offs });
  out.conv.push({ k, pad: D.toPadPoints(f), parcel: D.toParcelPoints(f), data: D.toFeatureData(f), dataZ: D.toFeatureData(f, { zAt, units: 'm' }) });
}
out.is.push(['none', D.isDrawn(null)], ['plain', D.isDrawn({ pts: [] })], ['bogus', D.isDrawn({ shape: 'spline' })]);
out.drawn = D.drawnShapes({ features: [F.line, { pts: [] }, F.rect] }).map((f) => f.id);
out.nodata = D.toFeatureData({ pts: [] });
out.need = D.NEED;
console.log(JSON.stringify(out));
