// Oracle for the EXTRUDE circle flag (commands3d.js extrude: makePrism(..., s.circle); CadCraft 0.17.0):
//   node extrude_circle_oracle.mjs <0.17.0 app dir> > data/extrude_circle_oracle.json
// The model text the drawing keeps after EXTRUDE of a circle (the solid keeps its true circle) and of a closed polygon.
const APP = process.argv[2];
const { Doc } = await import(APP + '/doc.js');
const M = await import(APP + '/model3d.js');
const run = (entity, h) => {
  const doc = new Doc();
  doc.load({ entities: [entity] });
  const e = doc.all()[0];
  const m3 = doc.model3d, k = m3.k;
  const o = M.outline2d(e);
  doc.change('EXTRUDE', () => { m3.change('Extrude', (m) => { M.makePrism(m, o.pts.map(([x, y]) => [x * k, y * k]), 0, h * k, 'Extrusion', e.type === 'circle'); }); });
  return { entity, h, snapshot: m3.snapshot(), curve: M.solidsOf(m3).map((s) => s.curve) };
};
console.log(JSON.stringify([
  run({ type: 'circle', cx: 5, cy: 5, r: 10 }, 20),
  run({ type: 'poly', closed: true, pts: [{ x: 0, y: 0, b: 0 }, { x: 8, y: 0, b: 0 }, { x: 8, y: 6, b: 0 }, { x: 0, y: 6, b: 0 }] }, 5),
]));
