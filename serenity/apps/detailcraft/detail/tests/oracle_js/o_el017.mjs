// DC_APP=<0.17.0 app folder> DC_TMP=<scratch folder> node --import ./reg.mjs o_el017.mjs <out.json>   (writes data/rc_elements_017_oracle.json)
// rc/elements.js of 0.17.0 on the scene of the 0.16 tests (beams, columns, a slab with a mesh layer, two walls; scene9 adds a column below c3):
//   helpers  cleanSettings, cleanElement (and its refusals), layout, stations, trueSpacing, pieces, codeOpts, the frames, aciCover;
//   bars     elementBars of the first eight elements under the default settings;
//   checks   elementBars + checkElement of the eight under aci and ec2 with a footing under c1 (its starters), and startersBelow of c1, c2, c3;
//   private  beamLayerBars, pruneLapBars, endSteps and castAbove (not exported: the file is copied with its names exported).
import fs from 'node:fs';
import path from 'node:path';
import { expose } from './expose.mjs';
const A = path.resolve((process.env.DC_APP || './app').replace(/\/?$/, '/'));
const E = await import(path.join(A, 'rc/elements.js'));
const X = await expose('rc/elements.js', ['beamLayerBars', 'pruneLapBars', 'endSteps', 'castAbove'], 'el');
const { BARS: RB } = await import(path.join(A, 'rebar.js'));
const { barOf } = await import(path.join(A, 'rc-detail.js'));
// the bars as rc-detail.js gives them to the generators: those of rebar.js and a size read from a file (Ø<d>)
const BARS = { get: (n) => barOf(n), has: (n) => !!barOf(n), values: () => RB.values() };
const J = (v) => JSON.parse(JSON.stringify(v === undefined ? null : v));
const r2 = (v) => v.map((x) => Math.round(x * 100) / 100);
const scene9 = [
{ "id": "c1", "kind": "column", "name": "C1", "x": 0, "y": 0, "z0": 0, "z1": 3000, "w": 400, "d": 400 },
{ "id": "c2", "kind": "column", "name": "C2", "x": 6000, "y": 0, "z0": 0, "z1": 3000, "w": 400, "d": 400 },
{ "id": "b1", "kind": "beam", "name": "B1", "a": [0, 0, 3000], "b": [6000, 0, 3000], "w": 300, "h": 600, "top": { "bar": "#6", "n": 2 }, "bot": { "bar": "#7", "n": 3 }, "skin": { "bar": "#4", "n": 2 }, "stir": { "bar": "#3", "hook": 135, "s": 250, "ends": { "len": 1200, "s": 125 }, "first": 50 } },
{ "id": "b2", "kind": "beam", "name": "B2", "a": [0, 0, 0], "b": [9000, 0, 0], "w": 350, "h": 700, "sup": [600, 600], "ends": { "top": "hook", "bot": "hook" }, "lap": { "top": 1300, "bot": 0 } },
{ "id": "c3", "kind": "column", "name": "C3", "x": 100, "y": 200, "z0": 0, "z1": 4200, "w": 400, "d": 450, "rot": 30, "top": "hook", "lap": 1400 },
{ "id": "s1", "kind": "slab", "name": "S1", "x": 0, "y": 0, "z": 3200, "L": 6000, "B": 4500, "t": 200, "top": { "on": true, "u": { "bar": "#4", "s": 300 }, "v": { "bar": "#5", "s": 300 } }, "edges": { "on": true, "bar": "#4", "s": 400 }, "open": [{ "x": 500, "y": -300, "w": 900, "h": 900 }], "mesh": { "bottom": { "type": { "name": "M1", "dL": 6, "dC": 6, "pL": 200, "pC": 200 } } } },
{ "id": "w1", "kind": "wall", "name": "W1", "a": [0, 0], "b": [8000, 0], "z0": 0, "z1": 3000, "t": 250, "cover": 25, "faces": 2, "u": { "bar": "#4", "s": 300, "rule": { "k": "fixed", "n": 27 } }, "v": { "bar": "#5", "s": 300 }, "open": [{ "at": 1000, "sill": 900, "w": 1200, "h": 1500 }], "top": "splice", "trim": { "bar": "Ø12.5" } },
{ "id": "w2", "kind": "wall", "name": "W2", "a": [500, 500], "b": [500, 6500], "z0": 100, "z1": 3100, "t": 200, "faces": 1, "ends": { "on": false, "bar": "#4" } },
{ "id": "c0", "kind": "column", "name": "C0", "x": 100, "y": 200, "z0": -3000, "z1": 0, "w": 400, "d": 450, "top": "splice" }
];
const settingsIn = [undefined, null, { "code": "ec2", "fc": 35, "fy": 500, "lambda": 0.8, "coating": "epoxy", "exposure": "exposed", "stock": 9000, "lapClass": "A", "colLap": "tension", "gammaC": 1.4, "gammaS": 1.15, "alphaCt": 0.9 }, { "code": "x", "fc": 5, "fy": 900, "lambda": 2, "coating": "gold", "exposure": "space", "lapClass": "C", "stock": 1000, "gammaC": 9, "alphaCt": 0.5 }, { "lapClear": 12, "lapArc": 40 }, { "lapClear": 25, "lapArc": 1 }];
const beam = { "kind": "beam", "name": "B1", "a": [0, 0, 3000], "b": [6000, 0, 3000], "w": 300, "h": 600, "cover": 40, "top": { "bar": "#6", "n": 2 }, "bot": { "bar": "#7", "n": 3 }, "skin": { "bar": "#4", "n": 2 }, "stir": { "bar": "#3", "hook": 90, "s": 250, "ends": { "len": 1200, "s": 125 }, "first": 50, "rule": { "k": "nAt", "n": 5 } }, "ends": { "top": "hook", "bot": "straight" }, "sup": [500, 500], "lap": { "top": 1200, "bot": 0 } }, col = { "kind": "column", "name": "C1", "x": 100, "y": 200, "z0": 0, "z1": 3000, "w": 400, "d": 450, "rot": 30, "cover": 40, "long": { "bar": "#8", "nw": 3, "nd": 2 }, "ties": { "bar": "#3", "hook": 135, "s": 300, "ends": { "len": 600, "s": 150 }, "first": 50, "ends": { "rule": { "k": "fixed", "n": 4 } } }, "top": "hook", "lap": 1500 };
const slab = { "kind": "slab", "name": "S1", "x": 0, "y": 0, "z": 3200, "L": 6000, "B": 4500, "t": 200, "rot": 0, "cover": { "bot": 20, "top": 25 }, "bot": { "u": { "bar": "#4", "s": 200, "rule": { "k": "fixed", "n": 7 } }, "v": { "bar": "#4", "s": 250 } }, "top": { "on": true, "u": { "bar": "#4", "s": 300 }, "v": { "bar": "#5", "s": 300 } }, "edges": { "on": true, "bar": "#4", "s": 400 }, "open": [{ "x": 500, "y": -300, "w": 900, "h": 900 }], "trim": { "bar": "#5" }, "lap": 900, "lapPlan": { "mode": "stagger", "at": [1000, 2000], "free": [{ "s": 3000, "e": 4000 }], "draw": "stack" }, "mesh": { "bottom": [{ "name": "M1", "dL": 6, "dC": 6, "pL": 200, "pC": 200 }], "top": [] } }, wall = { "kind": "wall", "name": "W1", "a": [0, 0], "b": [8000, 0], "z0": 0, "z1": 3000, "t": 250, "cover": 25, "faces": 2, "u": { "bar": "#4", "s": 300 }, "v": { "bar": "#5", "s": 300 }, "open": [{ "at": 1000, "sill": 900, "w": 1200, "h": 1500 }], "ends": { "on": false, "bar": "#4" }, "top": "splice", "trim": { "bar": "Ø12.5" }, "lap": 0, "mesh": { "near": [{ "name": "M2", "dL": 6, "dC": 6, "pL": 200, "pC": 200 }] } };
const refusalsIn = [
  null,
  { "kind": "footing" },
  { "kind": "beam" },
  { "kind": "beam", "a": [0, 0, 0], "b": [200, 0, 0] },
  { "kind": "beam", "a": [0, 0, 0], "b": [1000, 0, 2000] },
  { "kind": "beam", "a": [0, 0, 0], "b": [2000, 0, 0], "w": 50 },
  { "kind": "beam", "a": [0, 0, 0], "b": [2000, 0, 0], "cover": 5 },
  { "kind": "beam", "a": [0, 0, 0], "b": [2000, 0, 0], "top": { "bar": "nope" } },
  { "kind": "beam", "a": [0, 0, 0], "b": [2000, 0, 0], "stir": { "bar": "nope" } },
  { "kind": "column", "x": 0, "y": 0, "z0": 0, "z1": 200 },
  { "kind": "column", "x": 0, "y": 0, "z0": 0, "z1": 3000, "rot": 900 },
  { "kind": "slab", "x": 0, "y": 0, "z": 0, "L": 6000, "B": 4000, "open": [{ "x": 2900, "y": 0, "w": 500, "h": 500 }] },
  { "kind": "slab", "x": 0, "y": 0, "z": 0, "L": 6000, "B": 4000, "open": [{ "x": 10, "y": 0, "w": 500, "h": 500 }] },
  { "kind": "wall", "a": [0, 0], "b": [0, 0], "z0": 0, "z1": 3000 },
  { "kind": "wall", "a": [0, 0], "b": [4000, 0], "z0": 0, "z1": 3000, "open": [{ "at": 3800, "sill": 0, "w": 500, "h": 500 }] },
  { "kind": "wall", "a": [0, 0], "b": [4000, 0], "z0": 0, "z1": 3000, "t": 50 },
];
const priv = {"beamLayerBars":[{"w":300,"cover":40,"spec":{"bar":"#7","n":3},"stDb":9.525,"db":22.224999999999998},{"w":300,"cover":40,"spec":{"bar":"#7","n":4,"rule":{"k":"max"},"s":80},"stDb":9.525,"db":22.224999999999998},{"w":300,"cover":40,"spec":{"bar":"#7","n":4,"rule":{"k":"max"},"s":150},"stDb":9.525,"db":22.224999999999998},{"w":500,"cover":40,"spec":{"bar":"#7","n":3,"rule":{"k":"nAt","n":3},"s":100},"stDb":9.525,"db":22.224999999999998},{"w":500,"cover":40,"spec":{"bar":"#7","n":3,"rule":{"k":"nAt","n":9},"s":100},"stDb":9.525,"db":22.224999999999998},{"w":400,"cover":40,"spec":{"bar":"#7","n":2,"rule":{"k":"clear","g":60}},"stDb":9.525,"db":22.224999999999998},{"w":250,"cover":40,"spec":{"bar":"#7","n":6,"rule":{"k":"clear","g":10}},"stDb":9.525,"db":22.224999999999998},{"w":300,"cover":40,"spec":{"bar":"#7","n":3,"rule":{"k":"max"},"s":5000},"stDb":9.525,"db":22.224999999999998}],"pruneLapBars":[{"el":{"kind":"beam","w":300,"cover":40,"stir":{"bar":"#3"},"top":{"bar":"#6","n":3},"bot":{"bar":"#7","n":3}},"lp":{"mode":"equal","by":{"top":{"bars":{"0":[1],"1":[2],"5":[3]},"gone":[1,7]},"bottom":{"at":[5]}}}},{"el":{"kind":"beam","w":300,"cover":40,"stir":{"bar":"#3"},"top":{"bar":"#6","n":3},"bot":{"bar":"#7","n":3}},"lp":{"mode":"equal","by":{"top":{"bars":{"9":[3]},"gone":[8]}}}},{"el":{"kind":"beam","w":300,"cover":40,"stir":{"bar":"#3"},"top":{"bar":"#6","n":3},"bot":{"bar":"#7","n":3}},"lp":{"mode":"equal","by":{"top":{"at":[4]},"bottom":{"gone":[4]}}}},{"el":{"kind":"slab","w":300},"lp":{"mode":"equal","by":{"top":{"at":[4]}}}}],"endSteps":[{"zl":1200,"es":125},{"zl":1200,"es":1250},{"zl":0,"es":100},{"zl":100,"es":100},{"zl":101,"es":100},{"zl":999.9999999,"es":100},{"zl":600,"es":150}],"castAbove":[{"code":"aci","below":100,"h":200},{"code":"aci","below":250,"h":300},{"code":"aci","below":251,"h":300},{"code":"aci","below":300,"h":600},{"code":"aci","below":301,"h":600},{"code":"aci","below":200,"h":601},{"code":"aci","below":400,"h":700},{"code":"aci","below":350,"h":650},{"code":"aci","below":299,"h":600},{"code":"aci","below":301,"h":301},{"code":"aci","below":500,"h":900},{"code":"aci","below":650,"h":900},{"code":"aci","below":610,"h":900},{"code":"ec2","below":100,"h":200},{"code":"ec2","below":250,"h":300},{"code":"ec2","below":251,"h":300},{"code":"ec2","below":300,"h":600},{"code":"ec2","below":301,"h":600},{"code":"ec2","below":200,"h":601},{"code":"ec2","below":400,"h":700},{"code":"ec2","below":350,"h":650},{"code":"ec2","below":299,"h":600},{"code":"ec2","below":301,"h":301},{"code":"ec2","below":500,"h":900},{"code":"ec2","below":650,"h":900},{"code":"ec2","below":610,"h":900}]};
const records = (list) => list.map((e) => { const r = E.cleanElement(e, BARS); if (!r.ok) throw new Error('scene element refused: ' + e.id + ' ' + r.code); return { id: e.id, phase: 1, ...r.element }; });
const cb = E.cleanElement(beam, BARS), cc = E.cleanElement(col, BARS), cs = E.cleanElement(slab, BARS), cw = E.cleanElement(wall, BARS);
const xsP = E.stations(0, 6000, 1200, 125, 250, undefined, 0, null);
const badIssues = [];
const xsBad = E.stations(0, 6400, 1200, 125, 250, { ends: { k: 'fixed', n: 1 }, mid: { k: 'nAt', n: 99 } }, 20, badIssues);
const helpers = {
  kinds: E.KINDS, settingsDefaults: E.SETTINGS_DEFAULTS, defaults: E.DEFAULTS,
  settings: settingsIn.map((s) => E.cleanSettings(s)),
  cleaned: { beam: cb, col: cc, slab: cs, wall: cw },
  imported: E.cleanElement({ kind: 'beam', name: '  Imp\u0007ort ', a: [0, 0, 0], b: [2000, 0, 0], bars: 'imported' }, BARS),
  refusals: refusalsIn.map((e) => E.cleanElement(e, BARS)),
  layout: [[300, 100], [1000, 300], [250, 400], [90, 1000]].map(([w, s]) => E.layout(w, s)),
  stations: {
    plain: r2(xsP), short: r2(E.stations(0, 1500, 1200, 125, 250, undefined, 0, null)), exact: r2(E.stations(0, 2400, 1200, 125, 250, undefined, 0, null)),
    ruled: r2(E.stations(0, 6400, 1200, 125, 250, { ends: { k: 'fixed', n: 4 }, mid: { k: 'fixed', n: 5 } }, 0, null)),
    shortRule: r2(E.stations(0, 1800, 1200, 125, 250, { ends: { k: 'fixed', n: 3 } }, 0, null)),
    badRule: { xs: r2(xsBad), issues: badIssues },
  },
  trueSpacing: [E.trueSpacing(xsP, 0, 6000, 1200), E.trueSpacing(E.stations(0, 1500, 1200, 125, 250, undefined, 0, null), 0, 1500, 1200), E.trueSpacing([5], 0, 100, 10)],
  pieces: [E.pieces(0, 9000, 12000, 0, 0, 0), E.pieces(0, 15000, 12000, 700, 0, 0), E.pieces(0, 26000, 12000, 700, 300, 400)],
  codeOpts: E.codeOpts(E.cleanSettings({ code: 'ec2', fc: 35 }), { role: 'top' }),
  frames: { beam: E.beamFrame(cb.element), col: E.columnFrame(cc.element), slab: E.panelFrame(cs.element), wall: E.panelFrame(cw.element) },
  aciCover: [['slab', 'interior', 20], ['slab', 'interior', 40], ['beam', 'exposed', 16], ['beam', 'exposed', 20], ['column', 'earth', 40], ['wall', 'interior', 25]].map(([k, e, d]) => E.aciCover(k, e, d)),
};
// bars: the scene without the column below c3, no footings
const eight = records(scene9.slice(0, 8));
const barsSettings = E.cleanSettings();
const barsCtx = { settings: barsSettings, bars: BARS, elements: eight, footings: [] };
const bars = { settings: barsSettings, out: Object.fromEntries(eight.map((el) => [el.id, E.elementBars(el, barsCtx)])) };
// checks
const all = records(scene9);
const footings = [{ id: 'f1', x: 0, y: 0, top: 0, L: 300, B: 300, rotation: 0, starters: { on: true, bar: '#8', projection: 600 } }];
const checks = {};
for (const code of ['aci', 'ec2']) {
  const settings = E.cleanSettings({ code, fc: code === 'ec2' ? 30 : 28, fy: 420, stock: 12000, lapClass: 'B', colLap: 'compression', exposure: 'interior' });
  const ctx = { settings, bars: BARS, elements: all, footings };
  checks[code] = {};
  for (const el of all.slice(0, 8)) checks[code][el.id] = E.checkElement(el, E.elementBars(el, ctx), ctx);
}
{
  const ctx = { settings: E.cleanSettings({ code: 'aci', fc: 28, fy: 420, stock: 12000, lapClass: 'B', colLap: 'compression', exposure: 'interior' }), bars: BARS, elements: all, footings };
  checks.starters = { c1: E.startersBelow(all[0], ctx), c2: E.startersBelow(all[1], ctx), c3: E.startersBelow(all[4], ctx) };
}
const private_ = {
  beamLayerBars: priv.beamLayerBars.map((q) => ({ ...q, r: X.beamLayerBars({ w: q.w, cover: q.cover }, q.spec, q.stDb, q.db) })),
  pruneLapBars: priv.pruneLapBars.map((q) => { const lp = JSON.parse(JSON.stringify(q.lp)); X.pruneLapBars(q.el, lp, BARS); return { ...q, after: lp }; }),
  endSteps: priv.endSteps.map((q) => ({ ...q, r: X.endSteps(q.zl, q.es) })),
  castAbove: priv.castAbove.map((q) => ({ ...q, r: X.castAbove({ code: q.code }, q.below, q.h) })),
};
// the data files are plain ASCII: a letter outside it is written as \uXXXX
fs.writeFileSync(process.argv[2], JSON.stringify(J({ helpers, bars, checks, private: private_ })).replace(/[\u0080-\uffff]/g, (c) => '\\u' + c.charCodeAt(0).toString(16).padStart(4, '0')));
