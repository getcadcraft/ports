// node tests/fp21b5_sections_oracle.mjs <detailcraft-0.17.0 app dir>  > apps/detailcraft/detail/tests/data/fp21b5_sections_oracle.json
import { pathToFileURL } from 'node:url';
const app = process.argv[2] || '.';
const m = await import(pathToFileURL(app + '/shapes/sections.js').href);
const rows = m.sectionRows();
const dimKeys = ['d','bf','tw','tf','r','b','h','t','tNom','ro','ri','D'];
const out = { count: rows.length, rows: rows.map((p) => [p.name, p.family, p.kind, p.source,
  dimKeys.map((k) => (p[k] === undefined ? null : p[k])), p.areaPub, p.massPub, p.pub ? p.pub.units : null,
  p.pub ? Object.entries(p.pub).filter(([k]) => k !== 'units') : null]) };
const names = ['305x165x40 UB','UB305X165X40','l100x100x10','L100x100x10','L150x90x10','SHS100x5','shs100x5','HFRHS200x100x8','CFSHS50x3','CHS88.9x5','chs88.9x5.0','EA100x100x10','UEA200x100x12','203x203x46 UC','PFC300x100x46','100x100x10 EA','nonsense','UB','W12X26','w12x26','IPE300'];
out.find = names.map((n) => { const p = m.findSection(n); return [n, p ? p.name : null]; });
out.areas = rows.filter((_, i) => i % 7 === 0).map((p) => [p.name, m.exactArea(p), m.outline(p, 6).map((l) => l.length), m.outline(p, 6).flat().reduce((a, q) => a + q[0] + 2 * q[1], 0)]);
out.fam = ['UB','UC','PFC','EA','UEA','SHS','RHS','CHS','CFSHS','CFRHS','CFCHS'].map((f) => [f, m.familyRows(f).length]);
process.stdout.write(JSON.stringify(out));
