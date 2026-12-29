// node drawing_content_oracle.mjs > drawing_content_oracle.json
// Runs app/drawing-content.js (fillsOf, fillScale, takeFills, gradientName, the name rules) of CadCraft 0.17.0 over drawings
// with hatches of every kind (gradients, patterns the file defines, built-in ones, real-size, unusable, hostile).
const A = process.env.CC_APP || 'cadcraft-0.17.0/app';
const D = await import(A + '/drawing-content.js');
const G = await import(A + '/hatch-gradient.js');
const R = await import(A + '/hatch-real.js');

const L = (angle, x, y, dx, dy, ...dashes) => ({ angle, x, y, dx, dy, dashes });
const hatch = (o) => ({ type: 'hatch', loops: [[0, 0, 1, 0, 1, 1]], solid: false, ...o });
const g1 = { n: 'LINEAR', a: 0.5, c: 1, o: 0, t: 0, c1: '#ff0000', c2: '#0000ff' };
const g2 = { n: 'SPHERICAL', a: 0, c: 0, o: 1, t: 0.4, c1: '#00ff00', c2: '#000000' };
const g3 = { n: 'LINEAR', a: 0, c: 0, o: 0, t: 0, c1: '#112233', c2: '#445566', s: [[0, '#112233'], [0.5, '#778899'], [1, '#445566']] };
const gh = (g) => G.withGradient(hatch({}), g);
const brick = R.withReal(hatch({}), R.defaultReal('brick', 1));
const timber = R.withReal(hatch({}), R.defaultReal('timber', 1));
const srcs = {
  empty: {},
  hostile: { entities: [null, 5, 'x', { type: 'hatch' }, hatch({ pattern: '' }), hatch({ pattern: 'x'.repeat(300), patdef: [L(0, 0, 0, 1, 1)] }), hatch({ solid: true, pattern: 'FOO', patdef: [L(0, 0, 0, 1, 1)] })], layouts: 5, blocks: [null, { entities: 7 }, { entities: [hatch({ pattern: 'q', patdef: [L(0, 0, 0, 1, 1)] })] }] },
  grads: { entities: [gh(g1), gh(g1), gh(g2), hatch({ solid: true }), gh(g3)], layouts: [{ entities: [gh(g2)] }], blocks: [{ name: 'B', entities: [gh(g1)] }] },
  pats: { entities: [
    hatch({ pattern: 'mypat', patdef: [L(45, 0, 0, 0, 3.175), L(0, 1, 1, 2, 2, 1, -1)] }),
    hatch({ pattern: 'MYPAT', patdef: [L(45, 0, 0, 0, 3.175), L(0, 1, 1, 2, 2, 1, -1)] }),
    hatch({ pattern: 'MyPat', patdef: [L(45, 0, 0, 0, 3.175)] }),
    hatch({ pattern: 'ANSI31', patdef: [L(45, 0, 0, 0, 3.175)] }),
    hatch({ pattern: 'GRASS', patdef: [L(45, 0, 0, 0, 3.175)] }),
    hatch({ pattern: 'NOLINES' }),
    hatch({ pattern: 'ZERO', patdef: [L(0, 0, 0, 1, 0)] }),
    hatch({ pattern: 'BADNUM', patdef: [{ angle: 'a', x: 0, y: 0, dx: 1, dy: 1, dashes: [] }] }),
    hatch({ pattern: 'BADDASH', patdef: [L(0, 0, 0, 1, 1, 1, NaN)] }),
    hatch({ pattern: 'STRNUM', patdef: [{ angle: ' 10 ', x: '1e1', y: '0x10', dx: '2', dy: '3', dashes: [1, -1] }] }),
    hatch({ pattern: 'P10', patlines: [L(0, 0, 0, 1, 1)] }), hatch({ pattern: 'P2', patlines: [L(0, 0, 0, 1, 1)] }), hatch({ pattern: 'P1', patlines: [L(0, 0, 0, 1, 1)] }), hatch({ pattern: 'p10b', patlines: [L(0, 0, 0, 1, 1)] }),
    hatch({ pattern: 'MANY', patdef: Array.from({ length: 70 }, (_, i) => L(i, 0, 0, 1, 1)) }),
    hatch({ pattern: 'LONGDASH', patdef: [L(0, 0, 0, 1, 1, ...Array.from({ length: 40 }, (_, i) => (i % 2 ? -1 : 1)))] }),
    hatch({ pattern: 'ROUND', patdef: [L(0.1 + 0.2, 1 / 3, 2 / 3, 0.30000000000000004, 1.0000000004, 0.1234567891234)] }),
    { ...brick, pattern: 'BRICKSTRETCHER' }, { ...timber, pattern: 'TIMBER' },
    hatch({ pattern: 'EMPTYDEF', patdef: [] }),
  ] },
};
const out = { preds: {}, fills: {}, scale: [], take: [] };
// copies of the three one-line predicates of drawing-content.js (they are not exported)
const low = (s) => String(s).toLowerCase();
const isSystemBlock = (n) => n.startsWith('*') || /^CCLAYOUT_\d+$/i.test(n);
const isSystemLayer = (n) => n === '0' || low(n) === 'defpoints';
const isBuiltLinetype = (n) => /^(continuous|bylayer|byblock)$/i.test(n);
const goodName = (n) => typeof n === 'string' && n !== '' && n.length <= 255;
const same = (a, b) => a === b || (!!a?.bytes?.length && a.bytes.length === b?.bytes?.length && a.bytes.every((v, i) => v === b.bytes[i]));
out.preds.names = ['', '0', 'DefPoints', 'DEFPOINTS', 'defpoints2', '*D1', '*', 'CCLAYOUT_1', 'cclayout_22', 'CCLAYOUT_', 'CCLAYOUT_1a', 'Door', 'Continuous', 'BYLAYER', 'byblock', 'ByBlock ', 'bylayer\n', 'x'.repeat(255), 'x'.repeat(256), '\u0130', 'İ'.repeat(3)].map((n) => ({ n, block: isSystemBlock(n), layer: isSystemLayer(n), lt: isBuiltLinetype(n), good: goodName(n) }));
out.preds.bytes = [[[], []], [[1], [1]], [[1, 2], [1, 2]], [[1, 2], [1, 3]], [[1], [1, 2]]].map(([a, b]) => ({ a, b, r: same({ bytes: a }, { bytes: b }) }));
out.preds.find = [['Door', ['door', 'DOOR']], ['DOOR', ['Door', 'DOOR']], ['x', ['y']], ['X', ['x', 'X']]].map(([n, ks]) => { const m = new Map(ks.map((k) => [k, 1])); const f = (map, name) => { if (map.has(name)) return name; const l = low(name); for (const k of map.keys()) if (low(k) === l) return k; return null; }; return { n, ks, r: f(m, n) }; });
const norm = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? String(x) : x)));
for (const [k, s] of Object.entries(srcs)) {
  const f = D.fillsOf(s);
  out.fills[k] = norm({ src: s, fills: f });
}
const names = ['km', 'Km', 'millimeters', 'inches', 'feet', 'bogus', '', undefined, 'METERS', 'ussurveyfeet'];
for (const u of names) for (const lu of [undefined, 2, 3, 4]) for (const mm of [1, 25.4, 0, -1, 1000]) {
  out.scale.push({ meta: u === undefined ? {} : { units: u, ...(lu === undefined ? {} : { lunits: lu }) }, mm, k: D.fillScale({ meta: u === undefined ? {} : { units: u, ...(lu === undefined ? {} : { lunits: lu }) } }, mm) });
}
out.scale.push({ meta: null, mm: 1, k: D.fillScale({}, 1) }, { meta: 'none', mm: 1, k: D.fillScale(null, 1) });
out.gname = [g1, g2, g3].map((g) => D.gradientName(g));

// takeFills
const mapObj = (m) => (m ? [...m].map(([k, v]) => [k, v]) : null);
const runs = [
  { src: 'pats', picks: { hatches: ['MYPAT', 'ZERO', 'BADNUM', 'NOPE', 'MANY', 'ROUND', 'STRNUM', 'TIMBER', 'BRICKSTRETCHER'] }, opts: { mmPerUnit: 1, keepMine: true, mine: new Map(), fileLib: new Map() } },
  { src: 'pats', picks: { hatches: ['MYPAT', 'ROUND'] }, opts: { mmPerUnit: 1, replace: false, keepMine: false, mine: new Map([['mypat', { description: 'x', lines: [] }]]), fileLib: new Map() } },
  { src: 'pats', picks: { hatches: ['MYPAT', 'ROUND'] }, opts: { mmPerUnit: 1, replace: true, keepMine: true, mine: new Map([['Mypat', { description: 'x', lines: [] }]]), fileLib: new Map([['mYPAT', { description: 'y', lines: [] }]]) } },
  { src: 'pats', picks: { hatches: ['MYPAT', 'ROUND', 'STRNUM'] }, opts: { mmPerUnit: 1, keepMine: true, maxMine: 1, mine: new Map(), fileLib: new Map() } },
  { src: 'pats', picks: { hatches: ['STRNUM', 'TIMBER'] }, opts: { mmPerUnit: 25.4, keepMine: false, fileLib: new Map(), src: { meta: { units: 'millimeters' } } } },
  { src: 'grads', picks: { gradients: 'ALL' }, opts: { grads: new Map() } },
  { src: 'grads', picks: { gradients: 'ALL' }, opts: { grads: new Map(), maxGrads: 1 } },
  { src: 'grads', picks: { gradients: 'ALL' }, opts: { grads: 'SEED', replace: false } },
  { src: 'grads', picks: { gradients: 'ALL' }, opts: { grads: 'SEED', replace: true } },
  { src: 'grads', picks: { gradients: ['nope'] }, opts: { grads: new Map() } },
  { src: 'grads', picks: { gradients: 'ALL' }, opts: {} },
  { src: 'empty', picks: {}, opts: {} },
];
for (const r of runs) {
  const src = r.opts.src ? { ...srcs[r.src], ...r.opts.src } : srcs[r.src];
  const opts = { ...r.opts, src };
  const fl = D.fillsOf(src);
  let picks = { ...r.picks };
  if (picks.gradients === 'ALL') picks.gradients = fl.gradients.map((g) => g.key);
  if (opts.grads === 'SEED') { const gm = new Map(); gm.set(fl.gradients[0].name.toUpperCase(), G.cleanGradient({ n: 'LINEAR', c1: '#000000', c2: '#ffffff' })); gm.set('other', fl.gradients[1].gradient); opts.grads = gm; }
  const before = { mine: mapObj(opts.mine), lib: mapObj(opts.fileLib), grads: mapObj(opts.grads) };
  const res = D.takeFills(picks, opts);
  out.take.push(norm({ srcKey: r.src, srcMeta: r.opts.src || null, picks, opts: { mmPerUnit: opts.mmPerUnit ?? 1, replace: !!opts.replace, keepMine: !!opts.keepMine, maxMine: opts.maxMine ?? 200, maxGrads: opts.maxGrads ?? 50, has: { mine: !!opts.mine, lib: !!opts.fileLib, grads: !!opts.grads } }, before, res, after: { mine: mapObj(opts.mine), lib: mapObj(opts.fileLib), grads: mapObj(opts.grads) } }));
}
process.stdout.write(JSON.stringify(out));
