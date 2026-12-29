// node --import ./loader.mjs rs_oracle.mjs   (APP = the 0.17.0 app folder; default ./app is a symlink in this folder)
const APP = process.env.APP || './app';
const R = await import(APP + '/roadstd/roadstd.js');
const out = { ids: R.STANDARDS.map((s) => s.id), countries: R.countries(), byId: {}, status: R.STANDARDS.map((s) => R.statusOf(s)), statusNull: R.statusOf(null), cite: [], crossfall: [], trans: [], values: {}, checks: [] };
for (const id of [...out.ids, 'nope']) out.byId[id] = R.standardById(id) ? true : false;
for (const s of R.STANDARDS) {
  out.values[s.id] = R.listValues(s);
  for (const c of s.categories || []) {
    for (const val of [c.rm, c.rn, c.grade, c.crest?.min, { ref: 'zzz' }, null, {}]) out.cite.push({ id: s.id, cat: c.id, c: R.valueCitation(s, val) });
    out.cite.push({ id: s.id, cat: c.id, t: [R.citeText(R.valueCitation(s, c.rm)), R.citeText(null)] });
    for (const r of [-5, 0, 10, c.rm?.v - 1, c.rm?.v, c.rm?.v + 1, (c.rm?.v + c.rn?.v) / 2, c.rdm?.v, c.rn?.v - 0.5, c.rn?.v, c.rn?.v + 1, 1e6, NaN, Infinity]) {
      out.crossfall.push({ id: s.id, cat: c.id, r: String(r), cf: R.crossfall(s, c, r), tl: R.minTransitionLength(s, c, r) });
    }
  }
}
out.cfNull = [R.crossfall(null, null, 100), R.crossfall(null, {}, 100), R.minTransitionLength(null, {}, 100), R.crossfall(null, { superelev: { kind: 'x', normal: { v: 1 } }, rn: { v: 1 }, rm: { v: 1 } }, 5)];
// checkAlignment: arcs, spirals, straights, grades, curves
const ict = R.standardById('ictaal-2015'), vru = R.standardById('ictavru-2009'), arp = R.standardById('arp-1994');
const el = (type, o) => ({ type, ...o });
const els1 = [el('line', { len: 120, sta: 0 }), el('spiral', { len: 30, io: 'in', tr: 'clothoid', sta: 120 }), el('arc', { r: 450, len: 90, ccw: true, sta: 150 }), el('spiral', { len: 30, io: 'out', tr: 'cubic', sta: 240 }), el('line', { len: 80, sta: 270 }), el('arc', { r: 300, len: 60, ccw: true, sta: 350 }), el('line', { len: 40, sta: 410 }), el('arc', { r: 250, len: 60, ccw: false, sta: 450 }), el('arc', { r: 90, len: 40, ccw: false, sta: 510 }), el('spiral', { len: 10, io: 'cs', tr: 'clothoid', sta: 550 })];
const els2 = [el('arc', { r: 1500, len: 100, ccw: true, sta: 0 }), el('line', { len: 150, sta: 100 }), el('arc', { r: 700, len: 100, ccw: true, sta: 250 })];
const els3 = [el('arc', { r: 500, len: 100, ccw: true, sta: 0 }), el('spiral', { len: 20, io: 'in', sta: 100 }), el('line', { len: 50, sta: 120 }), el('arc', { r: 500, len: 100, ccw: false, sta: 170 }), el('curve', { len: 5, sta: 270 }), el('arc', { r: 480, len: 20, ccw: false, sta: 275 })];
const curves1 = [{ kind: 'crest', L: 200, g1: 0.03, g2: -0.02, pvi: 100, i: 0 }, { kind: 'sag', L: 150, g1: -0.02, g2: 0.03, pvi: 300, i: 1 }, { kind: 'sag', R: 3000, g1: 0.01, g2: 0.012, pvi: 400, i: 2 }, { kind: 'crest', circ: true, R: 8000, pvi: 500, i: 3 }, { kind: 'crest', L: 100, g1: 0.01, g2: 0.01, pvi: 600, i: 4 }, { kind: 'sag', L: 400, g1: -0.01, g2: 0.02, pvi: 700, i: 5 }];
const grades1 = [{ from: 0, to: 100, g: 0.03 }, { from: 100, to: 300, g: -0.07 }, { from: 300, to: 400, g: 0.0499 }, { from: 400.4, to: 500, g: -0.06 }];
for (const s of [ict, vru, arp]) for (const c of s.categories.length ? s.categories : [null]) for (const [en, e] of [['e1', els1], ['e2', els2], ['e3', els3]]) for (const toM of [1, 0.3048]) {
  out.checks.push({ std: s.id, cat: c?.id ?? 'x', e: en, toM, f: R.checkAlignment({ std: s, cat: c?.id ?? 'x', elements: e, curves: curves1, grades: grades1, toM }) });
}
out.checks.push({ std: 'ict', cat: 'obj', e: 'e1', toM: 1, f: R.checkAlignment({ std: ict, cat: ict.categories[2], elements: els1, curves: curves1, grades: grades1, toM: 1 }) });
out.checks.push({ std: 'none', cat: 'x', e: 'e1', toM: 1, f: R.checkAlignment({}) });
out.checks.push({ std: 'ict', cat: 'zz', e: 'e1', toM: 1, f: R.checkAlignment({ std: ict, cat: 'zz', elements: els1 }) });
console.log(JSON.stringify(out));
