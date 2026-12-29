// APP=<0.17.0 app folder> node --import ./loader.mjs rl_oracle.mjs > ../data/site3d_rail_oracle.json   (APP defaults to ./app)
// site3d-rail.js railInput, railMesh, ballastMesh, sleeperInstances, boxProto, rotateQ on hand-made corridor items (curved, canted, two tracks).
import { resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
const APP = resolve(process.env.APP || './app');
const imp = (f) => import(pathToFileURL(resolve(APP, f)).href);
const S = await imp('site3d.js'), R = await imp('site3d-rail.js');
const sum = (a) => { a = Array.from(a); let s = 0, w = 0; a.forEach((v, i) => { s += v; w += v * ((i % 13) + 1); }); return { n: a.length, sum: s, wsum: w, first: a.slice(0, 12), last: a.slice(-12) }; };
const dump = (B) => { const r = B.done(); return { positions: sum(r.positions), normals: sum(r.normals), colors: sum(r.colors), indices: sum(r.indices), owners: r.owners, triOwner: sum(r.triOwner) }; };
const mkSections = (n, nT, ang0, dAng, shift) => {
  const out = []; let x = 100, y = 200, a = ang0;
  for (let i = 0; i < n; i++) {
    const r = { x: -Math.sin(a) || 0, y: Math.cos(a) };   // across (left); `|| 0`: JSON would drop the sign of a negative zero, which atan2 reads
    const cant = 0.02 * Math.sin(i / 2);
    const tracks = [];
    for (let k = 0; k < nT; k++) {
      const c = k * 4.5;
      tracks.push({ c, slope: cant + 0.001 * k, rails: [{ o: c - 0.7175, z: 0.01 * i }, { o: c + 0.7175, z: 0.01 * i + cant }], sleeper: [{ z: 0.01 * i - 0.2 }, { z: 0.01 * i - 0.2 + cant }] });
    }
    const L = [{ o: 0, z: -0.3 }, { o: 2.1, z: -0.3 }, { o: 3.5, z: -0.9, code: 'TOE' }, { o: 4.5, z: -1.5, code: 'CESS' }];
    out.push({ sta: i * 7.5, track: { p: { x, y }, r, z0: 50 + i * 0.05 + shift, shape: { tracks, top: { L, R: L.map((q) => ({ ...q, o: -q.o })).reverse().reverse() } } } });
    x += 7.5 * Math.cos(a); y += 7.5 * Math.sin(a); a += dAng;
  }
  return out;
};
const rail = (material, rname, spacing) => ({ rail: rname, sleeper: { material, length: 2.6, width: 0.25, depth: 0.2, spacing } });
const items = [
  { kind: 'corridor', id: 'k1', name: 'Main line', rail: { units: 'm', rail: rail('concrete', '60E1', 0.6) }, sections: mkSections(8, 2, 0.3, 0.04, 0) },
  { kind: 'corridor', id: 'k2', name: 'Spur', rail: { units: 'ft', rail: rail('timber', '115RE', 2) }, sections: [...mkSections(5, 1, 1.1, -0.1, 3), { sta: 99 }] },
  { kind: 'corridor', id: 'k3', name: 'Unknown rail', rail: { units: 'm', rail: rail('mystery', 'nope', 0.65) }, sections: mkSections(4, 1, 0, 0, 1) },
  { kind: 'corridor', id: 'x1', name: 'No rail', sections: mkSections(4, 1, 0, 0, 1) },
  { kind: 'corridor', id: 'x2', name: 'One section', rail: { units: 'm', rail: rail('steel', '60E1', 1) }, sections: mkSections(1, 1, 0, 0, 1) },
  { kind: 'alignment', id: 'x3', rail: { units: 'm', rail: rail('steel', '60E1', 1) }, sections: mkSections(3, 1, 0, 0, 1) },
];
const O = { x: 90, y: 190, z: 40 }, exag = 3;
const L = (x, y, z) => [x - O.x, y - O.y, (z - O.z) * exag];
const palettes = [{}, { rail: '#ff0000', 'sleeper:timber': '#123456', ballast: '#00ff00' }];
const tracks = R.railInput(items);
const cases = palettes.map((C) => {
  const rb = S.meshBuilder(), bb = S.meshBuilder();
  const nr = R.railMesh(rb, tracks, L, C), nb = R.ballastMesh(bb, tracks, L, C);
  const sl = R.sleeperInstances(tracks, L, C, { name: 'Sleepers' });
  const sl2 = R.sleeperInstances(tracks, L, C, { name: 'Few', max: 25 });
  const inst = (s) => s && { key: s.key, shape: s.shape, name: s.name, count: s.count, at: sum(s.at), size: sum(s.size), rot: sum(s.rot), colors: sum(s.colors), owners: s.owners, instOwner: sum(s.instOwner) };
  return { C, nr, nb, rails: dump(rb), ballast: dump(bb), sleepers: inst(sl), few: inst(sl2) };
});
const bp = R.boxProto();
console.log(JSON.stringify({ origin: O, exag, items, tracks: tracks.map((t) => ({ id: t.id, n: t.sections.length, units: t.units })), cases, boxProto: { positions: Array.from(bp.positions), normals: Array.from(bp.normals), indices: Array.from(bp.indices) }, rotateQ: [[[0.1, 0.2, 0.3, 0.9], [1, 2, 3]], [[0, 0, 0.7071067811865476, 0.7071067811865476], [1, 0, 0]]].map(([q, v]) => [q, v, R.rotateQ(q, v)]) }));
