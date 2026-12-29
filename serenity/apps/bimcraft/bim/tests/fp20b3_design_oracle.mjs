// Node oracle for design-checks.js (BimCraft 0.17.0): node tests/fp20b3_design_oracle.mjs <out-file> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs';
import { load, clean } from './fp19f3_lib.mjs';
const APP = path.join(path.resolve(process.argv[3]), 'app');
const D = await load(APP, 'design-checks.js', { exports: ['kindNamed', 'onSolid'] });
const LV = await load(APP, 'living-checks.js');
const cases = [];
const prep = (i) => { const x = JSON.parse(JSON.stringify(i)); for (const k of ['stairs', 'ramps']) for (const s of x[k] || []) if (s.parts) s.parts = new Set(s.parts); if (x.covered) x.covered = new Set(x.covered); return x; };
const byObj = new Map(), inputs = {};
const rec = (fn, args, f) => { let out; try { out = clean(f(...args)); } catch (e) { out = { $throws: true }; } cases.push({ fn, args: args.map((a) => (byObj.has(a) ? { $ref: byObj.get(a) } : a)), out }); };
const poly = (x0, y0, x1, y1) => [[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
const house = () => ({
  walls: [
    { guid: 'w1', storey: 1, a: [0, 0], b: [6000, 0], len: 6000, t: 200, base: 0, height: 2700, building: 'B1', buildingName: 'House' }, { guid: 'w2', storey: 1, a: [6000, 0], b: [6000, 4000], len: 4000, t: 200, base: 0, height: 2700, building: 'B1', buildingName: 'House' },
    { guid: 'w3', storey: 1, a: [6000, 4000], b: [0, 4000], len: 6000, t: 200, base: 0, height: 2700, building: 'B1', buildingName: 'House' }, { guid: 'w4', storey: 1, a: [0, 4000], b: [0, 0], len: 4000, t: 200, base: 0, height: 2700, building: 'B1', buildingName: 'House' },
    { guid: 'w5', storey: 1, a: [3000, 0], b: [3000, 4000], len: 4000, t: 100, base: 0, height: 2700, building: 'B1', buildingName: 'House' },
  ],
  openings: [
    { guid: 'o1', kind: 'door', wall: 'w1', offset: 500, width: 900, height: 2100, top: 2100, sillAbs: 0, name: 'Front door' }, { guid: 'o2', kind: 'window', wall: 'w2', offset: 1000, width: 1200, height: 1200, top: 2100, sillAbs: 900, name: 'W1' },
    { guid: 'o3', kind: 'window', wall: 'w3', offset: 20, width: 1200, height: 1200, top: 2680, sillAbs: 900, name: 'W2' }, { guid: 'o4', kind: 'gap', wall: 'w5', offset: 1500, width: 1000, height: 2000, top: 2000, sillAbs: 0, name: 'Gap' },
    { guid: 'o5', kind: 'door', wall: 'w5', offset: 3000, width: 900, height: 2100, top: 2100, sillAbs: 0, name: 'D2' }, { guid: 'o6', kind: 'window', wall: 'w1', offset: 4900, width: 1200, height: 1200, top: 2900, sillAbs: 900, name: 'Past end' },
  ],
  doorPoints: [], levels: [{ storey: 1, name: 'Ground', elev: 0, building: 'B1' }, { storey: 2, name: 'First', elev: 3000, building: 'B1' }, { storey: 3, name: 'Roof', elev: 6000, building: 'B1' }],
  rooms: [
    { storey: 1, poly: poly(100, 100, 2950, 3900), holes: [], area: 2850 * 3800, name: 'Bedroom 1', labels: ['1', 'Bedroom 1', ''], walls: ['w1', 'w4'], guid: 'r1' },
    { storey: 1, poly: poly(3050, 100, 5900, 3900), holes: [], area: 2850 * 3800, name: 'Living', walls: ['w2'], guid: 'r2' },
    { storey: 1, poly: poly(3100, 150, 4000, 900), holes: [], area: 900 * 750, name: 'Bath', walls: [], guid: 'r3' },
    { storey: 1, poly: poly(4200, 150, 5000, 900), holes: [], area: 800 * 750, name: 'Cupboard X', walls: [], guid: 'r4', separated: true },
    { storey: 1, poly: poly(10, 10, 40, 40), holes: [], area: 900, name: 'shaft', guid: 'r5' },
  ],
  stairs: [], ramps: [], slabs: [], guards: [], solids: [],
});
const stairs = () => [
  { guid: 's1', name: 'Main', kind: 'straight', width: 800, riser: 210, tread: 240, parts: ['p1', 'p2'], walk: [{ x: 1000, y: 1000, z: 0 }, { x: 1000, y: 1250, z: 500 }, { x: 1000, y: 1500, z: 1000 }, { x: 1000, y: 1750, z: 1500 }, { x: 1000, y: 2000, z: 2100 }], ends: [{ x: 1000, y: 1000, z: 0, storey: 1, local: [1000, 1000] }, { x: 1000, y: 2000, z: 3000, storey: 2, local: [1000, 2000] }] },
  { guid: 's2', name: 'Spiral', kind: 'spiral', width: 1200, riser: 190, tread: 100, narrow: 40, narrowMin: 100, parts: [], walk: [], ends: [{ x: 0, y: 0, z: 0, storey: 1 }] },
  { guid: 's3', name: 'U', kind: 'u', width: 1000, riser: 180, tread: 260, winders: { going: 150, goingMin: 200, narrow: 30, narrowMin: 50 }, cant: { held: 2, treads: 10, side: 'left' }, parts: [], walk: [], ends: [] },
];
const slabs = () => [
  { guid: 'f0', name: 'Ground floor', kind: 'floor', poly: poly(0, 0, 6000, 4000), holes: [], z0: -200, z1: 0, edge: true, level: 0, storey: 1 },
  { guid: 'f1', name: 'First floor', kind: 'floor', poly: poly(0, 0, 6000, 4000), holes: [poly(800, 1200, 1400, 2300)], z0: 2800, z1: 3000, edge: true, level: 3000, storey: 2 },
  { guid: 'f2', name: 'Sunk', kind: 'floor', poly: poly(1000, 1000, 2000, 2000), holes: [], z0: 2300, z1: 2400, edge: true, level: 3000, storey: 2 },
  { guid: 'f3', name: 'Ceiling', kind: 'ceiling', poly: poly(0, 0, 6000, 4000), holes: [], z0: 2700, z1: 2800, level: 0 },
  { guid: 'f4', name: 'Podium', kind: 'floor', poly: poly(7000, 0, 9000, 2000), holes: [], z0: 2600, z1: 3000, edge: true, level: 0 },
];
const variants = [];
const V = (name, f) => { const i = house(); f(i); variants.push([name, i]); };
V('house', () => {});
V('no outside flag + stairs', (i) => { i.stairs = stairs(); });
V('slabs and stairs', (i) => { i.stairs = stairs(); i.slabs = slabs(); i.solids = [{ a: [0, 0], b: [6000, 0], t: 200, z0: 2900, z1: 4000 }]; i.guards = [{ points: [[6000, 0], [6000, 4000]], z: 3000, height: 1000 }]; });
V('external flags', (i) => { i.walls.forEach((w, k) => { if (k < 4) w.external = true; }); });
V('external all inside', (i) => { i.walls.forEach((w) => { w.external = true; }); });
V('no rooms', (i) => { i.rooms = []; });
V('no openings', (i) => { i.openings = []; i.walls.forEach((w, k) => { if (k < 4) w.external = true; }); });
V('strange door point', (i) => { i.openings = []; i.walls.forEach((w, k) => { if (k < 4) w.external = true; }); i.doorPoints = [{ guid: 'd', storey: 1, points: [[1, 1]] }]; });
V('shaped and curved', (i) => { i.walls[0].shaped = true; i.walls[2].bulge = 0.3; i.walls[2].len = 6300; i.walls[3].shaped = true; });
V('courtyard', (i) => { i.rooms.push({ storey: 1, poly: poly(100, 100, 2950, 3900), holes: [], area: 1e7, name: 'Courtyard' }); i.walls[4].external = true; });
V('ramps', (i) => { i.ramps = [{ guid: 'rp1', name: 'Ramp', width: 800, slope: 8, parts: [], walk: [{ x: 3500, y: 500, z: 0 }], ends: [{ x: 3500, y: 500, z: 0, storey: 1, local: [3500, 500] }] }, { guid: 'rp2', name: 'Ramp 2', width: 1200, slope: 12, ruleSet: 'ada', ruleBroken: [{ rule: 'run', word: 'run', measured: 12, allowed: 9, unit: 'm' }], parts: [], walk: [], ends: [] }, { guid: 'rp3', name: 'Ramp 3', width: 1500, slope: 20, ruleSet: 'x', parts: [], walk: [], ends: [] }]; i.slabs = slabs(); });
V('covered', (i) => { i.stairs = stairs(); i.covered = ['s1|width', 's1|riser', 's1|headroom', 's2|tread']; i.slabs = slabs(); });
V('levels only', (i) => { i.walls = []; i.openings = []; i.rooms = [{ storey: 1, poly: poly(0, 0, 3000, 3000), area: 9e6, name: 'A', separated: true }, { storey: 2, poly: poly(0, 0, 3000, 3000), area: 9e6, name: 'B', separated: true }, { storey: 3, poly: poly(0, 0, 3000, 3000), area: 9e6, name: 'C', separated: true }]; i.stairs = [{ guid: 's', name: 'S', width: 1000, riser: 180, tread: 280, walk: [], ends: [{ x: 0, y: 0, z: 0, storey: 1 }, { x: 0, y: 0, z: 3000, storey: 2 }] }]; });
V('empty', (i) => { Object.keys(i).forEach((k) => delete i[k]); });
const LIM = [{}, { endRoom: 10, topRoom: 300, roomLive: 0, stairWidth: 700, headroom: 2300, guardDrop: 200, roomMin: 'x' }, { people: 3, legShort: 900, perBath: 100, stairRiser: 99999, rampSlope: '10', guardHeight: null }, null, [], 5, { endRoom: '', roomMin: 0.05, doorLanding: 3000 }];
variants.forEach(([name, input]) => {
  byObj.set(input, name); inputs[name] = input;
  const small = name === 'house' || name === 'shaped and curved';
  for (const fn of ['openingChecks', 'stairChecks', 'edgeChecks']) for (const lim of LIM.slice(0, 3)) rec(fn, [input, lim], (i, l) => D[fn](prep(i), D.cleanLimits(l).values));
  rec('roomChecks', [input, {}], (i, l) => D.roomChecks(prep(i), D.cleanLimits(l).values));
  rec('roomChecks', [input, LIM[1]], (i, l) => D.roomChecks(prep(i), D.cleanLimits(l).values));
  rec('stairLevelChecks', [input], (i) => D.stairLevelChecks(prep(i)));
  rec('outsideWalls', [input], (i) => [...D.outsideWalls(prep(i))]);
  rec('entryChecks', [input], (i) => D.entryChecks(prep(i)));
  rec('bedroomChecks', [input], (i) => D.bedroomChecks(prep(i)));
  for (const lim of LIM) rec('runDesignChecks', [input, lim], (i, l) => D.runDesignChecks(prep(i), l));
  for (const r of input.rooms || []) rec('roomHasWayIn', [r, input], (a, b) => D.roomHasWayIn(a, prep(b)));
  for (const s of [...(input.stairs || []), ...(input.ramps || [])]) rec('headroomOf', [s, input.slabs || []], (a, b) => { const x = D.headroomOf(prep({ stairs: [a] }).stairs[0], b); return x ? { height: x.height, slab: x.slab.guid, at: x.at } : null; });
  if (small) for (const w of input.walls || []) for (const s of [0, 1, 777, w.len]) rec('wallPoint', [w, s], (a, b) => D.wallPoint(a, b));
  if (small) for (const w of input.walls || []) for (const e of ['a', 'b']) rec('cornerAt', [w, input.walls, e], (a, b, c) => D.cornerAt(a, b, c));
});
for (const l of LIM) { rec('cleanLimits', [l], (x) => D.cleanLimits(x)); }
for (const k of ['nearend', 'nearhead', 'stairnarrow', 'riserhigh', 'treadnarrow', 'windernarrow', 'roomsmall', 'door.landing', 'ct.height', 'groundhang', 'shellout', 'legshort', 'bathsshort', 'weird', 'nodoor']) for (const from of [{}, { endRoom: 'yours', roomLive: 'yours', legShort: 'yours' }]) rec('basisOf', [k, from], (a, b) => D.basisOf(a, b));
for (const t of [['Bath'], ['Master bath'], ['Salle de bain'], ['Sala  de máquinas'], ['Living'], ['', 'Closet'], ['storeroom'], ['Hall'], ['hallway 2'], ['Garde-manger'], ['Pantry/Larder'], ['bañó'], ['WC1'], [], ['', null, 'plant']]) rec('isSmallRoomName', t, (...a) => D.isSmallRoomName(...a));
for (const [a, b] of [[10, false], [10, true], [6.5, false], [0.123456789, false], [1234567.891, true], [0, false], [99999.99999, false], [1e-7, true], [3.0000049, false]]) rec('roomAreaText', [a, b], (x, y) => D.roomAreaText(x, y));
for (const t of [['Bedroom'], ['Master'], ['BR 2'], ['Master Bath'], ['Bed 3', 'closet'], ['bdrm'], ['Living'], ['Guest bedroom 1'], ['', ''], ['BR'], ['Bed 2 hall']]) rec('isBedroomName', t, (...a) => D.isBedroomName(...a));
const pieces = [{ guid: 'p1', family: 'fam-wc', name: 'x' }, { guid: 'p2', family: 'generic:basin', name: 'Hand Basin' }, { guid: 'p3', name: 'Urinal 2', storey: 2, level: 'First' }, { guid: 'p4', name: 'Drinking Fountain' }, { guid: 'p5', name: 'Mystery', sanitary: 'TOILETPAN', level: 'Ground' }, { guid: 'p6', name: 'Mystery', sanitary: 'NOPE' }, { guid: 'p7', name: 'Kitchen sink', level: 'Ground', storey: 1 }, { guid: 'p8', name: 'Wash-basin' }, { guid: 'p9', name: 'chair' }, { guid: 'p10', family: 'fam-bed', name: 'Bed', w: 1500, d: 2000 }, { guid: 'p11', name: 'Bath tub', level: 'Ground' }, { guid: 'p12', name: 'shower stall' }];
for (const marks of [{}, { p9: 'wc', p6: 'none', p1: 'none', p3: 'sink', p10: 'bogus' }]) { for (const p of pieces) rec('fixtureKindOf', [p, marks], (a, b) => D.fixtureKindOf(a, b)); rec('fixtureCount', [pieces, marks], (a, b) => D.fixtureCount(a, b)); }
for (const p of pieces) for (const m of [{}, { p10: 'bed' }]) rec('roleOf', [p, m], (a, b) => LV.roleOf(a, b));
for (const t of [['Hello, wor-ld'], ['en-suite  Bath', 'x'], [], ['A_b C', null, 'd']]) rec('wordsOf', t, (...a) => LV.wordsOf(...a));
for (const s of ['toilet', 'WCs', 'wc', 'Drinking  Fountains', 'bathtub', 'sinks', 'basin', 'x', '', 'urinals', 'bath', 'Shower']) rec('kindNamed', [s], (a) => D.kindNamed(a));
const TABLES = ['toilet, Ground, 2\nbasin, All, 3\nshower,,1', 'Kind,Level,Wanted\nwc;First;2\nurinal\t\t4\nsink, Ground, x\nbogus, A, 1\ntoilet, Ground', '\n\n  \nwc, First Floor, 12\r\nbath; , 7', 'only text', '', 'toilet, A, B, 3\ntoilet, All, 1234567\n  fountain , All , 2  ', 'toilet,Ground,2,,,', 'hdr,x\ntoilet,All,1'];
for (const t of TABLES) rec('fixtureTable', [t], (a) => D.fixtureTable(a));
rec('fixtureTable', [null], (a) => D.fixtureTable(a)); rec('fixtureTable', ['x,y,1\n'.repeat(5000)], (a) => { const r = D.fixtureTable(a); return { rows: r.rows.length, errors: r.errors.length, last: r.errors[r.errors.length - 1] }; });
const found = D.fixtureCount(pieces, {});
const tbl = D.fixtureTable(TABLES[0]).rows.concat(D.fixtureTable(TABLES[1]).rows);
const LEVELS = [{ storey: 1, name: 'Ground' }, { storey: 2, name: 'First' }];
rec('fixtureCompare', [tbl, found, LEVELS], (a, b, c) => D.fixtureCompare(a, b, c)); rec('fixtureCompare', [[], found, LEVELS], (a, b, c) => D.fixtureCompare(a, b, c)); rec('fixtureCompare', [tbl, [], []], (a, b, c) => D.fixtureCompare(a, b, c)); rec('fixtureCompare', [tbl, found], (a, b) => D.fixtureCompare(a, b));
rec('readTypedLimits', [], () => D.readTypedLimits());
fs.writeFileSync(process.argv[2], JSON.stringify({ inputs, cases }));
