// DC_APP=<0.17.0 app folder> node --import ./reg.mjs o_placed.mjs <out.json> ../data/rc_handbars_oracle.json   (writes data/rc_placed_sheet_017_oracle.json)
// rc/sheets.js placedSheet of 0.17.0: the drawing of a lapped placed bar for each lapped record of the rc_handbars oracle (the `lapped` list, its `r` and the
// settings `si` it was made under), on A3, A1 and A4 in turn. Words come through a stand-in w(key, vars) = key{name=value,...}; a text is 0.55 h a letter wide,
// 0.6 h in bold; the marks are P<n><letter> of the groups; the notes are a concrete line, the length of the first lap and two fixed notes.
import fs from 'node:fs';
import path from 'node:path';
const A = path.resolve((process.env.DC_APP || './app').replace(/\/?$/, '/'));
const Hb = await import(path.join(A, 'rc/handbars.js'));
const Sh = await import(path.join(A, 'rc/sheets.js'));
const Rb = await import(path.join(A, 'rebar.js'));
const J = (v) => JSON.parse(JSON.stringify(v === undefined ? null : v));
const hand = JSON.parse(fs.readFileSync(process.argv[3], 'utf8'));
const settings = [{ code: 'aci', fc: 28, fy: 420, stock: 12000, lapClass: 'B' }, { code: 'ec2', fc: 30, fy: 500, stock: 6000, lapArc: 15 }];
const papers = { A3: { w: 420, h: 297, key: 'A3', k: 1 }, A1: { w: 841, h: 594, key: 'A1', k: 2 }, A4: { w: 297, h: 210, key: 'A4', k: 0.7 } };
const w = (key, vars) => (vars && Object.keys(vars).length ? key + '{' + Object.entries(vars).map(([k, v]) => k + '=' + v).join(',') + '}' : key);
const textWidth = (s, h, bold) => [...s].reduce((n, ch) => n + (ch.codePointAt(0) > 0xffff ? 2 : 1), 0) * h * (bold ? 0.6 : 0.55);
const out = [];
for (const l of hand.lapped) {
  const s = settings[l.si];
  const groups = Hb.placedGroups([l.r], Rb.BARS, s);
  const info = groups[0]?.lapInfo;
  if (!info || !info.bars?.[0]?.laps?.length) continue;
  const paper = ['A3', 'A1', 'A4'][out.length % 3];
  const marks = groups.map((g, i) => ({ group: i, mark: 'P' + (i + 1) + String.fromCharCode(97 + i) }));
  const notes = ['Concrete 28 MPa', 'Lap ' + info.bars[0].laps[0].len, 'a note', 'another'];
  const item = { name: 'P1', info, groups, marks: marks.map((m) => ({ group: groups[m.group], mark: m.mark })), notes, n: 2, total: 4 };
  const o = { paper: papers[paper], textWidth, w, model: 'Tower', ref: 'R-7', date: '2026-12-29', bar: (n) => Rb.BARS.get(n), barLabel: (n) => '#' + n, shapeCode: (sh) => 'SC-' + sh, scheduleDims: (sh, d) => [d.A, d.B, d.C], codeName: 'ACI 318', codesName: 'ACI', first: 0, lapArc: s.lapArc };
  out.push({ k: l.k, pi: l.pi, si: l.si, paper, r: l.r, marks, notes, sheet: J(Sh.placedSheet(item, o)) });
}
console.error(out.length);
fs.writeFileSync(process.argv[2], JSON.stringify(J(out)));
