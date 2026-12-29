// node --import ./loader.mjs co_oracle.mjs > corridor_ranges_oracle.json   (APP = the 0.17.0 app folder; default ./app)
// corridor.js 0.17: corridorPatch with templates (walkTemplates): feature-template `ranges` (rangeControl: offsets, source lines,
// last row wins), `noEnd` sides (edgeEnd, and the end condition's own ground tie taken off).
import { resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
const APP = resolve(process.env.APP || './app');
const imp = (f) => import(pathToFileURL(resolve(APP, f)).href);
const C = await imp('corridor.js'), AL = await imp('alignment.js'), PR = await imp('profile.js'), T = await imp('tin.js'), TP = await imp('templates.js');
const pis = [{ x: 0, y: 0, r: 0 }, { x: 200, y: 0, r: 0 }, { x: 400, y: 120, r: 300 }, { x: 600, y: 120, r: 0 }];
const pvis = [{ sta: 0, z: 103, L: 0 }, { sta: 300, z: 106, L: 60 }, { sta: 640, z: 102, L: 0 }];
const pts = [];
for (let x = -100; x <= 800; x += 25) for (let y = -150; y <= 300; y += 25) pts.push({ x, y, z: 100 + 4 * Math.sin(x / 90) + 3 * Math.cos(y / 70) });
const surface = T.buildSurface({ points: pts, breaklines: [] }).surface;
const al = AL.buildAlignment({ pis, start: 0 }), pr = PR.buildProfile(pvis);
const tpls = TP.exampleTemplates('ft');
const side = (uses, end, noEnd) => ({ uses: uses.map((tpl) => ({ tpl })), ...(end ? { end: { tpl: end } } : {}), ...(noEnd ? { noEnd: true } : {}) });
const reg = (L, R) => [{ from: 0, L, R }];
const line = [{ x: 0, y: 14, z: 104 }, { x: 200, y: 14.5, z: 105 }, { x: 400, y: 100, z: 107 }, { x: 600, y: 134, z: 103 }];
const lineL = [{ x: 0, y: -15, z: 101 }, { x: 600, y: -15, z: 109 }];
const scen = {
  plain: { regions: reg(side(['ex-lanes'], 'ex-daylight'), side(['ex-lanes'], 'ex-daylight')) },
  off: { regions: reg(side(['ex-lanes'], 'ex-daylight'), side(['ex-lanes'], 'ex-daylight')), ranges: [{ code: 'EOP', from: 100, to: 300, off: 16, off2: 20 }] },
  off_one: { regions: reg(side(['ex-lanes'], 'ex-daylight'), side(['ex-lanes'], 'ex-daylight')), ranges: [{ code: 'EOP', from: 100, to: 300, off: 16 }, { code: 'EOP', from: 200, to: 250, off: 9, off2: 10 }] },
  off_zero_len: { regions: reg(side(['ex-lanes'], 'ex-daylight'), side(['ex-lanes'], 'ex-daylight')), ranges: [{ code: 'EOP', from: 150, to: 150, off: 13, off2: 40 }] },
  src: { regions: reg(side(['ex-lanes'], 'ex-daylight'), side(['ex-lanes'], 'ex-daylight')), ranges: [{ code: 'EOP', from: 20, to: 580, src: 'f1', line, z: true }, { code: 'EOP', from: 20, to: 580, src: 'f2', line: lineL }] },
  src_noz: { regions: reg(side(['ex-lanes'], 'ex-daylight'), side(['ex-lanes'], 'ex-daylight')), ranges: [{ code: 'EOP', from: 0, to: 600, src: 'f1', line }] },
  other_code: { regions: reg(side(['ex-lanes'], 'ex-daylight'), side(['ex-lanes'], 'ex-daylight')), ranges: [{ code: 'NOPE', from: 0, to: 600, off: 30 }, { code: 'DL', from: 0, to: 600, off: 30 }] },
  noend_tie: { regions: reg(side(['ex-lanes', 'ex-ditch'], null, true), side(['ex-lanes', 'ex-ditch'])) },
  noend_dl: { regions: reg(side(['ex-lanes', 'ex-daylight'], null, true), side(['ex-lanes', 'ex-daylight'], null, true)) },
  noend_none: { regions: reg(side(['ex-lanes', 'ex-curb'], null, true), side(['ex-lanes'], null, true)) },
  noend_wall: { regions: reg(side(['ex-lanes', 'ex-wall'], null, true), side(['ex-lanes', 'ex-wall'])) },
  ranges_with_end: { regions: reg(side(['ex-lanes', 'ex-curb', 'ex-walk'], 'ex-ditch'), side(['ex-lanes'], 'ex-ditch')), ranges: [{ code: 'FL', from: 50, to: 450, off: 15, off2: 18 }, { code: 'DL', from: 50, to: 450, off: 40 }, { code: 'BW', from: 300, to: 500, off: 25 }] },
};
const out = [];
for (const [k, s] of Object.entries(scen)) {
  const asm = { ...C.defaultAssembly('ft'), step: 25, regions: s.regions, templates: new Map(tpls.map((t) => [t.id, t])), ...(s.ranges ? { ranges: s.ranges } : {}) };
  const r = C.corridorPatch(surface, al, pr, asm, { units: 'ft' });
  const sec = (r.info.sections || []).map((q) => ({ sta: q.sta, L: q.det ? q.det.L : q.L, R: q.det ? q.det.R : q.R }));
  out.push({ k, asm: { regions: s.regions, ranges: s.ranges || [] }, r: { problems: r.problems, region: r.region && r.region.length, breaklines: r.breaklines.length, points: r.points.length, sections: sec, lines: Object.entries(r.info.lines).map(([k, v]) => ({ k, n: v.length, sx: v.reduce((a, p) => a + p.x, 0), sy: v.reduce((a, p) => a + p.y, 0), sz: v.reduce((a, p) => a + p.z, 0) })) } });
}
console.log(JSON.stringify({ pis, pvis, pts, templates: tpls, cases: out }));
