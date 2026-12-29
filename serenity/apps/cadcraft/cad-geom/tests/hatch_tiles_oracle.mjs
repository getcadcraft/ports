// Oracle for hatch_tiles.rs / hatch.rs (hatch.js 0.17.0, landscape and paving patterns):
//   node hatch_tiles_oracle.mjs <0.17.0 app dir> > data/hatch_tiles_oracle.json
const APP = process.argv[2];
const H = await import(APP + '/hatch.js');
const fx = (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? String(v) : v);
const J = (o) => JSON.parse(JSON.stringify(o, fx));
const out = { names: H.patternNames(), rng: [], tiles: {}, hatch: [] };
for (const seed of [0, 1, 1101, 7213, 4294967301, -1, 3.7]) { const r = H.seededRandom(seed); out.rng.push({ seed, v: Array.from({ length: 6 }, () => r()) }); }
for (const n of H.patternNames().slice(16)) {
  const t = H.PATTERN_TILES[n];
  out.tiles[n] = { U: t.U, V: t.V, scale: t.scale, aspect: t.aspect ?? 1, polys: t.polys ?? [], strokes: t.strokes ?? [], tiling: t.tiling, lines: J(H.tileLines(t)) };
}
const sq = [0, 0, 100, 0, 100, 60, 0, 60, 0, 0];
const summ = (p) => {
  if (!p) return null;
  let sum = 0; for (const q of p) sum += (q.x1 ?? 0) + (q.y1 ?? 0) + (q.x2 ?? 0) + (q.y2 ?? 0);
  return { n: p.length, sum, first: p.slice(0, 2), last: p.slice(-2) };
};
for (const n of H.patternNames().slice(16)) for (const o of [{}, { pscale: 2, pangle: 0.5 }, { piso: false, ox: 1.5, oy: -2 }, { pscale: -1, pangle: 'x' }]) {
  const e = { type: 'hatch', loops: [sq], solid: false, pattern: n.toLowerCase(), ...o };
  out.hatch.push({ n, o, r: J(summ(H.hatchLines(e, { meta: {} }))) });
}
const dense = { type: 'hatch', loops: [[0, 0, 1e6, 0, 1e6, 1e6, 0, 1e6, 0, 0]], solid: false, pattern: 'GRASS' };
out.hatch.push({ n: 'GRASS', o: 'dense', r: J(summ(H.hatchLines(dense, { meta: {} }))) });
console.log(JSON.stringify(out));
