// DC_APP=<0.17.0 app folder> DC_KEYONLY=1 node --import ./reg.mjs o_clean_rc.mjs <out.json>   (writes data/clean_rc_017_oracle.json)
// rc-detail.js cleanRc of 0.17.0: a mixed bag of settings, mesh types, elements (bad kinds, short ones, empty ids, phases) and loose bars; null; settings only; empty.
import fs from 'node:fs';
import path from 'node:path';
const A = path.resolve((process.env.DC_APP || './app').replace(/\/?$/, '/'));
const Rd = await import(path.join(A, 'rc-detail.js'));
const J = (v) => JSON.parse(JSON.stringify(v === undefined ? null : v));
const j = {
  settings: { code: 'ec2', fc: 35, stock: 9000 },
  meshTypes: [{ name: 'M1', dL: 6, dC: 6, pL: 200, pC: 200 }, { name: 'M1', dL: 8 }, { name: 'M2', dL: 2 }, { name: '', dL: 6 }],
  elements: [
    { kind: 'beam', name: 'B1', a: [0, 0, 3000], b: [4000, 0, 3000], w: 300, h: 600, phase: 2, id: 'e1' },
    { kind: 'footnote', name: 'X' },
    { kind: 'beam', a: [0, 0, 0], b: [100, 0, 0] },
    { kind: 'wall', name: 'W1', a: [0, 0], b: [5000, 0], z0: 0, z1: 3000, phase: 0, id: 'w1' },
    { kind: 'beam', name: 'B1', a: [0, 0, 3000], b: [4000, 0, 3000], w: 300, h: 600, phase: 1000, id: '' },
  ],
  loose: [
    { id: 'x1', pts: [[0, 0, 0], [1000, 0, 0]], db: 12.7, rc: 50 },
    { id: 'x2', pts: [[0, 0, 0]] },
    { pts: [[0, 0, 0], [0, 800, 0]], db: 19, rc: 40, bar: '#6', host: { guid: 'G1', cls: 'IfcBeam', name: 'B9' } },
  ],
};
const out = { rc: J(Rd.cleanRc(j)), nulls: J(Rd.cleanRc(null)), onlySettings: J(Rd.cleanRc({ settings: {} })), empty: J(Rd.cleanRc({})) };
fs.writeFileSync(process.argv[2], JSON.stringify(out));
