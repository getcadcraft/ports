// CC_APP=<0.17.0 app folder> node toolpalettes_oracle.mjs > toolpalettes_oracle.json
// Runs app/toolpalettes.js (CadCraft 0.17.0) with Date.now and Math.random fixed (so the ids it makes are the same every run) on
// hostile and ordinary tools, tabs, sets and files. checkDef (the clipboard reader) is run here for every block tool and its answer
// stored in `defs`, keyed by the JSON of the input: the Rust port is given those answers.
const A = process.env.CC_APP || 'cadcraft-0.17.0/app';
Date.now = () => 1700000000000; Math.random = () => 0.5;
const T = await import(A + '/toolpalettes.js');
const J = (v) => JSON.parse(JSON.stringify(v ?? null));
const defs = [];
const rec = (block, def) => { let r; try { r = J(T.checkDef(block, def)); } catch (e) { r = { error: 'threw' }; } defs.push({ block, def: J(def), r }); return r; };
const def = (n = 'B') => ({ blocks: [{ name: n, base: { x: 0, y: 0 }, entities: [{ type: 'line', x1: 0, y1: 0, x2: 1, y2: 1, layer: '0' }] }], layers: [], units: 'mm' });
const out = { };
const ids = [];
// ---- plain helpers
out.unique = [[[], 'A'], [['a'], 'A'], [['A', 'a (2)', 'A (3)'], 'A'], [['B'], 'A']].map(([t, n]) => ({ t, n, r: T.uniqueName(t, n) }));
out.move = [[5, 0, 4], [5, 4, 0], [5, 2, 2], [5, -1, 2], [5, 5, 0], [5, 1, 99], [5, 3, -9], [0, 0, 0], [1, 0, 0]].map(([n, from, to]) => { const l = Array.from({ length: n }, (_, i) => i); const r = T.moveItem(l, from, to); return { n, from, to, r, l }; });
out.consts = [T.TP_STORE, T.TP_FORMAT, T.TP_VERSION, T.TP_EXT, T.TP_SIZES, T.TP_LIMITS];
const ids0 = []; ids0.push(T.newId(), T.newId()); out.newIds = ids0; out.emptySet = T.emptySet(); out.newTab = [T.newTab('  Doors\u0001x '), T.newTab(''), T.newTab(' ' + 'n'.repeat(100))];
out.cmd = [['Lbl', 'LINE'], ['', 'CIRCLE 0,0 5'], ['  ', ' m '], [' x\u0001y ', 'z'.repeat(5000)], ['\u{1f600}'.repeat(50), 'a']].map(([n, m]) => ({ n, m, r: T.commandTool(n, m) }));
const toolHatch = [{ id: 'h1', kind: 'hatch', pattern: 'ANSI31', scale: 2, angle: 45, layer: 'Hat', color: '#00ff00' }, { kind: 'hatch', pattern: 'GRADIENT', gradient: { n: 'LINEAR', c1: '#ff0000', c2: '#0000ff' }, color: 5, layer: '', angle: 10, scale: 1 }, { kind: 'hatch', pattern: 'SOLID', color: 300 }, { kind: 'hatch', pattern: 'GRADIENT', gradient: null }, null];
out.settings = [{ pattern: 'ANSI31', scale: 2, angle: 45, layer: 'Hat', color: 5 }, { pattern: 'GRADIENT', scale: 1, angle: 0, layer: '', color: 5, gradient: { n: 'x' } }, { pattern: 'X', scale: 1, angle: 90, color: 0, real: { kind: 'timber' } }, { pattern: 'X', scale: 1, angle: -30, color: null }, { pattern: 'S', scale: 3, angle: 180, layer: 'L', color: undefined }].map((t) => ({ t: J(t), r: J(T.hatchSettings(t)) }));
out.defDrawing = [{ def: def() }, { def: { blocks: [], layers: [{ name: 'L' }], units: '' } }].map((t) => ({ t, r: J(T.defDrawing(t)) }));
// ---- cleanTool
const tools = [
  { id: 'c1', kind: 'command', name: 'Go', macro: 'LINE' }, { kind: 'command', macro: '  ' }, { kind: 'command', macro: 'CIRCLE', name: '', ask: 'abc' }, { kind: 'command', macro: 5 }, { kind: 'command', macro: 'X'.repeat(5000) }, { id: 'bad id', kind: 'command', macro: 'Y' },
  { kind: 'hatch', pattern: 'ANSI31' }, { kind: 'hatch', pattern: 'ANSI31', scale: -1, angle: 'x', color: 'red' }, { kind: 'hatch', pattern: 'NOPE' }, { kind: 'hatch', pattern: 'SOLID', layer: 'A\u0001', layerDef: { name: 'A ', color: 3, plot: false, linetype: 'DASH' } }, { kind: 'hatch', pattern: 'constructor' }, { kind: 'hatch', pattern: 'toString' }, { kind: 'hatch', pattern: '' },
  { kind: 'hatch', pattern: 'GRADIENT' }, { kind: 'hatch', pattern: 'GRADIENT', gradient: { n: 'LINEAR', c1: '#ff0000', c2: '#0000ff' } }, { kind: 'hatch', pattern: 'GRADIENT', gradient: { n: 'RADIAL', c1: '#00ff00', c2: '#000000', a: 30 } }, { kind: 'hatch', pattern: 'GRADIENT', gradient: { o: 1, s: [[0, '#ff0000'], [1, '#00ff00']] } },
  { kind: 'hatch', pattern: 'MYPAT', patdef: [{ angle: 0, x: 0, y: 0, dx: 0, dy: 5, dashes: [3, -2, 'x', 1] }] }, { kind: 'hatch', pattern: 'MYPAT', patdef: [{ angle: 0, x: 0 }] }, { kind: 'hatch', pattern: 'MYPAT', patdef: [] }, { kind: 'hatch', pattern: 'BRICKSTRETCHER', real: { kind: 'brick' } }, { kind: 'hatch', pattern: 'TIMBER', real: { kind: 'timber', w: 90, d: 45, gap: 10 } },
  { kind: 'block', block: 'B', def: def(), scale: 2, rotation: 90, explode: true, layer: 'L' }, { kind: 'block', block: 'B', def: def(), scale: 0 }, { kind: 'block', block: 'B', def: { blocks: 'x' } }, { kind: 'block', block: 5, def: def() }, { kind: 'block', block: 'Z', def: def('B') }, { kind: 'block', block: 'B', def: def(), name: 'Mine', layerDef: { name: '', color: 'x' }, scale: 1e13, rotation: Infinity },
  { kind: 'other' }, { }, 'x', 5, [], null,
];
for (const t of tools) if (t && t.kind === 'block') rec(t.block, t.def);
out.clean = []; for (const t of tools) for (const keepAsk of [false, true]) { let r; try { r = J(T.cleanTool(t, { keepAsk })); } catch (e) { r = 'threw'; } out.clean.push({ t: J(t), keepAsk, r }); }
// ---- from entity
const doc = { layers: new Map([['Hat', { name: 'Hat', color: 4, plot: true, linetype: 'DASHED' }], ['0', { name: '0', color: 7, on: true }]]), blocks: new Map() };
const xdGrad = (o) => { const t = JSON.stringify(o); const rows = []; for (let i = 0; i < t.length; i += 200) rows.push([1000, t.slice(i, i + 200)]); return { CADCRAFT_GRAD: rows }; };
const hat = [
  { type: 'hatch', layer: 'Hat', color: 3, pattern: 'ANSI31', pscale: 2, pangle: Math.PI / 4 }, { type: 'hatch', solid: true, color: '#aabbcc' }, { type: 'hatch', pattern: 'user', pscale: 0 }, { type: 'hatch', pattern: 'weird', pscale: 1 }, { type: 'hatch', pattern: 'weird', patlines: [{ angle: 0, x: 0, y: 0, dx: 0, dy: 2, dashes: [] }] },
  { type: 'hatch', pattern: 'weird', patdef: [{ angle: 10, x: 1, y: 2, dx: 3, dy: 4, dashes: [1, -1] }], pscale: 3, pangle: 1 }, { type: 'hatch', pattern: 'weird', patdef: [{ angle: 'a' }] }, { type: 'hatch', xd: xdGrad({ n: 'LINEAR', c1: '#ff0000', c2: '#0000ff' }), color: 1 }, { type: 'hatch', xd: { CADCRAFT_GRAD: [[1000, '{bad']] } },
  { type: 'hatch', pattern: '  ansi32 ', layer: '' }, { type: 'line' }, null, { type: 'hatch', pattern: 'x'.repeat(200), patlines: [{ angle: 0, x: 0, y: 0, dx: 0, dy: 2 }] },
];
out.hatchTool = hat.map((e) => { let r; try { r = J(T.hatchToolFromEntity(doc, e)); } catch (x) { r = 'threw'; } return { e: J(e), r }; });
out.layers = [...doc.layers].map(([k, v]) => [k, J(v)]);
// ---- sets
const tabs = [{ id: 'T1', name: 'Doors', tools: [tools[0], tools[6], tools[17], tools[22]] }, { id: 'T1', name: 'Dup id', tools: [{ kind: 'command', macro: 'A', id: 'c1' }, { kind: 'command', macro: 'B' }] }, { name: '', tools: 'x' }, null, { id: 'T3', name: 'Many', tools: [] }];
const raws = [{ format: T.TP_FORMAT, version: 1, tabs, size: 'list', open: true, active: 'T3' }, { format: T.TP_FORMAT, tabs: [], active: 'zz' }, { format: 'other' }, null, { format: T.TP_FORMAT, tabs, size: 'weird', active: 'nope' }, { format: T.TP_FORMAT, tabs: [{ id: 'q', name: 'x', tools: [{ kind: 'command', macro: 'a', ask: 'AB1' }] }], active: 'q' }];
for (const t of tools) if (t && t.kind === 'block') rec(t.block, t.def);
out.cleanSet = raws.map((raw) => { let r; try { const x = T.cleanSet(raw); r = J(x); } catch (e) { r = 'threw'; } return { raw: J(raw), r }; });
const texts = [JSON.stringify({ format: T.TP_FORMAT, version: 1, tabs }), '\ufeff' + JSON.stringify({ format: T.TP_FORMAT, version: 1, tabs: [{ name: 'A', tools: [{ kind: 'command', macro: 'X' }, { kind: 'command', macro: 'Y' }, { kind: 'hatch', pattern: 'SOLID' }] }] }), 'not json', '[]', 'null', JSON.stringify({ format: T.TP_FORMAT, version: 2, tabs }), JSON.stringify({ format: T.TP_FORMAT, version: 1.5, tabs }), JSON.stringify({ format: T.TP_FORMAT, version: 0, tabs }), JSON.stringify({ format: T.TP_FORMAT, version: 1, tabs: [] }), JSON.stringify({ format: T.TP_FORMAT, version: 1, tabs: [{ name: 'only bad', tools: [{ kind: 'x' }] }] }), JSON.stringify({ format: 'no', version: 1 }), 'x'.repeat(40e6 + 1)];
out.readSet = texts.map((t) => { let r; try { r = J(T.readSet(t)); } catch (e) { r = 'threw'; } return { text: t.length > 5000 ? { repeat: 'x', n: t.length } : t, r }; });
// export / mark / trust / count / merge, in one story
const story = [];
const set = T.cleanSet({ format: T.TP_FORMAT, version: 1, tabs: [{ id: 'A', name: 'Alpha', tools: [{ id: 'a1', kind: 'command', macro: 'LINE', name: 'L' }, { id: 'a2', kind: 'hatch', pattern: 'ANSI31', name: 'H' }] }, { id: 'B', name: 'Beta', tools: [{ id: 'b1', kind: 'command', macro: 'X', ask: 'q1' }] }], active: 'B' }).data;
story.push({ step: 'set', v: J(set) });
story.push({ step: 'exportAll', v: T.exportSet(set) }, { step: 'exportB', v: T.exportSet(set, ['B']) }, { step: 'exportNone', v: T.exportSet(set, []) }, { step: 'exportMiss', v: T.exportSet(set, ['zz']) });
const rs = T.readSet(JSON.stringify({ format: T.TP_FORMAT, version: 1, tabs: [{ id: 'A', name: 'ALPHA', tools: [{ id: 'a1', kind: 'command', macro: 'LINE', name: 'L' }, { id: 'a9', kind: 'command', macro: 'ARC', name: 'l' }, { id: 'a2', kind: 'hatch', pattern: 'ANSI31', name: 'H2' }, { id: 'zz', kind: 'command', macro: 'LINE', name: 'L' }] }, { id: 'N', name: 'New', tools: [{ id: 'n1', kind: 'command', macro: 'Q' }] }, { id: 'E', name: 'Empty', tools: [] }] }));
story.push({ step: 'read', v: J(rs) });
const batch = T.markImported(rs.tabs); story.push({ step: 'mark', v: batch, tabs: J(rs.tabs) });
story.push({ step: 'merge', v: J(T.mergeTabs(set, rs.tabs)), set: J(set) });
story.push({ step: 'count', v: T.batchCount(set, batch), b: T.batchCount(set, 'q1'), none: T.batchCount(set, 'nope') });
T.trustBatch(set, batch); story.push({ step: 'trust', v: T.batchCount(set, batch), set: J(set) });
T.trustBatch(set, 'q1'); story.push({ step: 'trust2', set: J(set) });
const merge2 = T.mergeTabs(set, rs.tabs); story.push({ step: 'merge again', v: J(merge2), set: J(set) });
const full = T.cleanSet({ format: T.TP_FORMAT, tabs: [] }).data; for (let i = 0; i < 100; i++) full.tabs.push({ id: 'x' + i, name: 'T' + i, tools: [] });
story.push({ step: 'merge full', v: J(T.mergeTabs(full, rs.tabs)), n: full.tabs.length });
out.story = story;
out.nextIdSeq = T.newId();
out.defs = defs;
console.log(JSON.stringify(out));
