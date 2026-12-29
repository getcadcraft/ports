// Node oracle for handle-math.js (0.17.0): a table of calls { fn, args, out }.
//   node tests/handle_math_oracle.mjs <partcraft-0.17.0>/app > tests/data/handle_math_oracle.json
const appDir = new URL((process.argv[2] || '.').replace(/\/?$/, '/'), 'file://' + process.cwd() + '/');
const H = await import(new URL('handle-math.js', appDir).href);
const S = await import(new URL('sketch.js', appDir).href);
const jn = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? (Number.isNaN(x) ? 'NaN' : x > 0 ? 'Inf' : '-Inf') : x === undefined ? null : x)));
const calls = [];
const call = (fn, ...args) => { let out; try { out = jn(H[fn](...args)); } catch (e) { out = { threw: String(e.message) }; } calls.push({ fn, args: jn(args), out }); };
const front = { o: [0, 0, 0], x: [1, 0, 0], y: [0, 1, 0], n: [0, 0, 1] };
const odd = { o: [1, 2, 3], x: [0, 0, -1], y: [1, 0, 0], n: [0, -1, 0] };
const rect = S.newSketch(); S.addRect(rect, [0, 0], [10, 6]);
const circ = S.newSketch(); S.addCircle(circ, [4, 4], 3);
const open = S.newSketch(); S.addLine(open, [0, 0], [5, 5]);
const two = S.newSketch(); S.addRect(two, [-5, -2], [3, 9]); S.addCircle(two, [20, 1], 2);
const sks = [rect, circ, open, two, S.newSketch(), null, undefined];
for (const sk of sks) call('profileMiddle', sk);
for (const sk of sks) for (const fr of [front, odd]) {
  for (const f of [{ type: 'extrude', id: 'e1', end: 'blind', depth: 5 }, { type: 'extrude', id: 'e2', end: 'mid', depth: 8, op: 'cut', reverse: true }, { type: 'extrude', id: 'e3', end: 'through', depth: 5 }, { type: 'extrude', id: 'e4', end: 'blind', depth: 0 }, { type: 'extrude', end: 'blind', depth: 3, reverse: true }, { type: 'box' }]) call('extrudeHandle', f, fr, sk);
  for (const f of [{ type: 'revolve', id: 'r1', angle: 90 }, { type: 'revolve', id: 'r2', angle: 200, reverse: true }, { type: 'revolve', id: 'r3', angle: 90, end: 'to' }, { type: 'revolve', id: 'r4', angle: 0 }]) for (const ax of [{ o: [0, 0, 0], d: [0, 1, 0] }, { o: [1, 1, 1], d: [3, 0, 4] }, null]) call('revolveHandle', f, ax, fr, sk);
}
call('extrudeHandle', { type: 'extrude', end: 'blind', depth: 5 }, null, rect); call('extrudeHandle', null, front, rect);
for (const fr of [front, odd, null]) for (const f of [
  { type: 'shape', kind: 'box', id: 's1', height: 5, at: [2, 3], length: 4, width: 6, centred: false, angle: 30 }, { type: 'shape', kind: 'box', id: 's2', height: 5, at: [2, 3], length: 4, width: 6, centred: true }, { type: 'shape', kind: 'cylinder', id: 's3', height: 7, at: [0, 0], op: 'cut' },
  { type: 'shape', kind: 'ellipsoid', id: 's4', height: 7, at: [1, 1], reverse: true }, { type: 'shape', kind: 'sphere', height: 7, at: [1, 1] }, { type: 'shape', kind: 'tube', height: 0, at: [1, 1] }, { type: 'shape', kind: 'dome', id: 's5', height: 2, at: [5, 5], angle: 90, reverse: true, op: 'cut' }]) call('shapeHandle', f, fr);
const dfaces = [{ n: [0, 0, 1], at: [1, 2, 3] }, { axis: { o: [0, 0, 0], d: [0, 0, 2] }, at: [3, 0, 1] }, { axis: { o: [0, 0, 0], d: [0, 0, 2] }, at: [0, 0, 1] }, { n: [0, 0, 0.1], at: [1, 1, 1] }, { n: [1, 0, 0], at: [1, 1, 1], second: true }, {}, null];
for (const face of dfaces) for (const f of [{ type: 'draft', id: 'd1', angle: 5, angle2: 7 }, { type: 'draft', id: 'd2', angle: NaN }, { type: 'draft', id: 'd3', angle: 3 }, { type: 'draft', id: 'd4', angle: 3, angle2: 'x' }, { type: 'box' }]) call('draftHandle', f, face);
const pfaces = [{ name: 'a@p1#1', at: [10, 0, 0] }, { name: 'b@p1#1', at: [12, 0, 0] }, { name: 'c@p1#2', at: [20, 0, 0] }, { name: 'a@p1#3', at: [1, 1, 1] }, { name: 'x@c1#1', at: [5, 0, 0] }, { name: 'y@c1#1', at: [5, 2, 0] }, { name: 'z@p1#4', at: [0, 5, 0] }, { name: 'q@p1#1' }, { name: 'a@p2#6', at: [3, 3, 3] }, { name: 'a@p2#1', at: [3, 4, 5] }];
const lp = { type: 'lpattern', id: 'p1', count: 3, spacing: 5, count2: 2, spacing2: 4, layers: 2, layerSpacing: 6, back: 0 };
for (const f of [lp, { ...lp, both: true }, { ...lp, spacing: 0 }, { ...lp, spacing: 0, spacingIs: 'gap' }, { ...lp, count: 1 }, { ...lp, extent: 'to' }, { ...lp, id: 'zz' }, { type: 'cpattern', id: 'c1', count: 4, angle: 90 }, { type: 'cpattern', id: 'c1', count: 4, angle: 360 }, { type: 'cpattern', id: 'c1', count: 1, angle: 90 }, { type: 'cpattern', id: 'c1', count: 4, angle: 0 }, { type: 'box' }, { ...lp, id: 'p2', count: 3, count2: 2, spacing2: 0, spacingIs: 'gap' }, { ...lp, id: 'p2', layerSpacing: 0 }, { ...lp, id: 'p2', layers: 1 }, { ...lp, both2: true }])
  for (const info of [{ dir: [1, 0, 0], dir2: [0, 1, 0], layer: [0, 0, 1], axis: { o: [0, 0, 0], d: [0, 0, 1] }, step: 30 }, { dir: [0, 2, 0] }, { axis: { o: [0, 0, 1], d: [0, 1, 1] }, step: -45 }, { axis: { o: [0, 0, 0], d: [0, 0, 1] }, step: 0 }, {}, null, { dir: [1, 0, 0], step: 10 }]) {
    call('patternHandle', f, pfaces, info); call('patternExtraHandles', f, pfaces, info); call('countHandle', f, pfaces, info); call('sizeHandles', f, { faces: pfaces, pattern: info });
  }
call('countHandle', { type: 'cpattern', id: 'c1', count: 3, angle: 90, angleStep: 10 }, pfaces, { axis: { o: [0, 0, 0], d: [0, 0, 1] }, step: 20 });
call('countHandle', { type: 'cpattern', id: 'c1', count: 4, angle: 120, angleStep: 15, angleStepGrow: 10 }, pfaces, { axis: { o: [0, 0, 0], d: [0, 0, 1] }, step: -20 });
call('countHandle', { type: 'cpattern', id: 'c1', count: 4, angle: 120, angleStep: 15 }, pfaces, { axis: { o: [0, 0, 0], d: [0, 0, 1] }, step: -20 });
const bodies = [{ id: 'b1', bbox: { min: [0, 0, 0], max: [10, 10, 4] } }, { id: 'b2@sp#1', bbox: { min: [0, 0, 0], max: [5, 5, 2] } }, { id: 'b3@sp#2', bbox: { min: [5, 5, 0], max: [9, 9, 3] } }, { id: 'nb' }];
for (const f of [{ type: 'split', id: 'sp', offset: 2 }, { type: 'split', id: 'sp2', body: 'b1' }, { type: 'split', id: 'sp3', body: 'nope' }, { type: 'split', id: 'sp', pieces: 3 }, { type: 'split', id: 'sp', tool: { kind: 'sketch' } }, { type: 'split', id: 'q', pieces: 1, offset: -3 }, { type: 'box' }])
  for (const info of [{ o: [0, 0, 1], n: [0, 0, 1] }, { o: [1, 1, 1], n: [1, 1, 0] }, { n: [0, 0, 1] }, null]) { call('splitHandle', f, info, bodies); call('splitHandle', f, info, []); call('splitHandle', f, info, null); }
const walls = [{ axis: [0, 0, 1], c: [0, 0, 0], d: 10, kind: 'boss' }, { axis: [0, 0, 1], c: [20, 0, 0], d: 4, kind: 'hole' }];
for (const f of [{ type: 'offsetface', id: 'o1', distance: 3 }, { type: 'offsetface', id: 'o2', distance: -3, to: 'x' }, { type: 'offsetface', id: 'o3', distance: NaN }, { type: 'offsetface', id: 'o4', distance: 0.5 }, { type: 'movefaceX', distance: 1 }])
  for (const info of [{ dir: [0, 0, 1], at: [1, 2, 3] }, { walls, wallFirst: true }, { walls, dir: [1, 0, 0], at: [0, 0, 0] }, { walls, dir: [1, 0, 0], at: [0, 0, 0], wallFirst: true }, { walls: [] , dir: [0, 1, 0], at: [1, 1, 1] }, { walls: [walls[0]] }, {}, null])
    for (const point of [undefined, [5, 0, 0], [20, 2, 3]]) call('offsetfaceHandle', f, info, point);
for (const f of [{ type: 'moveface', id: 'm1', distance: 2 }, { type: 'moveface', id: 'm2', distance: -25 }, { type: 'moveface', id: 'm3', distance: NaN }, { type: 'box' }]) for (const info of [{ dir: [0, 1, 0], at: [1, 1, 1] }, { dir: [0, 1, 0] }, null]) call('movefaceHandle', f, info);
const rnd = (extra) => ({ round: { axis: { o: [0, 0, 0], d: [0, 0, 1] }, ends: [{ h: 5, c: [0, 0, 5], r: 4, r0: 2 }, { h: 0, c: [0, 0, 0], r: 6, r0: 3 }], ...extra }, factor: 1.5, factor2: 2 });
for (const f of [{ type: 'scaleface', id: 'sf', factor: 2, mode: 'both' }, { type: 'scaleface', id: 'sf', factor: 2, mode: 'one', factor2: 3 }, { type: 'scaleface', id: 'sf', factor: 2, mode: 'one' }, { type: 'scaleface', id: 'sf', factor: 0.5 }, { type: 'box' }])
  for (const info of [rnd({}), rnd({ end: 'hi' }), rnd({ end: 'lo' }), rnd({ u: [1, 0, 0], v: [0, 1, 0] }), rnd({ u: [1, 0, 0], v: [0, 1, 0], end: 'hi' }), rnd({ axis: { o: [1, 1, 1], d: [0, -3, 0] }, end: 'hi' }), rnd({ ends: [{ h: 0, c: [0, 0, 0], r: 6, r0: 0 }] }), { at: [1, 1, 1], n: [0, 1, 0], reach: 5 }, { at: [1, 1, 1], n: [0.3, 0.2, 0.9], reach: 5 }, { at: [1, 1, 1], n: [0, 1, 0], reach: 0 }, {}, null])
    call('scalefaceHandles', f, info);
// size handles
const fq = (id, tag, k, extra) => ({ name: `${id}.${tag}:${k}`, at: [1, 1, 0], ...extra });
const fillFaces = [
  fq('f1', 'blend', 0, { axis: { o: [0, 0, 0], d: [0, 0, 1] }, r: 2 }), fq('f1', 'blend', 1, { axis: { o: [5, 5, 0], d: [0, 0, 1] }, r: 1 }),
  { name: 'top', n: [0, 0, 1], o: [0, 0, 5], at: [0, 0, 5] }, { name: 'side', n: [1, 0, 0], o: [4, 0, 0], at: [4, 0, 0] }, { name: 'side', n: [1, 0, 0], o: [8, 0, 0], at: [8, 0, 0] }, { name: 'front', n: [0, -1, 0], o: [0, -3, 0], at: [0, -3, 0] }];
const edges = [{ at: [3, 3, 5], faces: ['top', 'side'] }, { at: [3, 3, 5], faces: ['side', 'front'] }, { at: [3, 3, 5] }, { faces: ['top'] }];
for (const f of [{ type: 'fillet', id: 'f1', r: 2, edges }, { type: 'fillet', id: 'f1', by: 'width', w: 3, edges }, { type: 'fillet', id: 'f1', r: 2, full: [] }, { type: 'fillet', id: 'f1', r: 0, edges }, { type: 'fillet', id: 'f1', r: 2 }, { type: 'fillet', id: 'f1', r: 2, edges: [{ at: [3, 3, 5], faces: ['nope'] }, edges[0]] }, { type: 'fillet', id: 'f9', r: 2, edges }])
  call('sizeHandles', f, { faces: fillFaces });
call('sizeHandles', { type: 'fillet', id: 'f2', r: 2, edges: [{ at: [3, 0, 0] }] }, { faces: [fq('f2', 'blend', 0, { surf: { type: 'torus', c: [0, 0, 0], d: [0, 0, 1], R: 5, r: 1.5 } })] });
call('sizeHandles', { type: 'fillet', id: 'f2', r: 2, edges: [{ at: [0, 0, 0] }] }, { faces: [fq('f2', 'blend', 0, { surf: { type: 'torus', c: [0, 0, 0], d: [0, 0, 1], R: 5, r: 1.5 } })] });
call('sizeHandles', { type: 'fillet', id: 'f2', r: 2 }, { faces: [{ ...fq('f2', 'blend', 0, { r: 2 }), at: [0, 0, 0] }] });
const chFaces = [fq('c1', 'bevel', 0, { n: [0.7071, 0, 0.7071], o: [3, 0, 4], at: [3.5, 1, 4.5] }), fq('c1', 'bevel', 1, { at: [2, 2, 2] }), fq('c1', 'bevel', 2, { n: [0, 0, 1], o: [0, 0, 5], at: [1, 1, 5] }), { name: 'top', n: [0, 0, 1], o: [0, 0, 5], at: [0, 0, 5] }, { name: 'side', n: [1, 0, 0], o: [4, 0, 0], at: [4, 0, 0] }];
for (const f of [{ type: 'chamfer', id: 'c1', d: 2, edges }, { type: 'chamfer', id: 'c1', d: 0, edges }, { type: 'chamfer', id: 'c1', d: 2 }, { type: 'chamfer', id: 'c1', d: 2, edges: [{}, { at: [2, 2, 5] }, { at: [3, 3, 4], faces: ['top', 'side'] }] }, { type: 'chamfer', id: 'c1', d: 2, edges: [{ at: [3, 0, 5] }, { at: [3, 3, 5], faces: ['top', 'side'] }, { at: [3, 3, 5], faces: ['top', 'side'] }] }]) call('sizeHandles', f, { faces: chFaces });
const corners = [{ p: [0, 0, 0], edges: [{ u: [1, 0, 0], d: 2 }, { u: [0, 1, 0], d: 3 }, { u: [0, 0, 1], d: 4 }] }, { p: [5, 5, 5], edges: [{ u: [-1, 0, 0], d: 1 }] }, { p: [1, 2, 3], edges: [{ u: [0, 1, 0], d: 1 }, { u: [0, 0, 1], d: 1 }, { u: [1, 0, 0], d: 1 }] }, { p: [0, 0, 0], edges: [] }, { p: [9, 9, 9], edges: [{ u: [1, 0, 0], d: 1 }] }, { p: [8, 9, 9], edges: [{ u: [1, 0, 0], d: 1 }] }];
for (const f of [{ type: 'chamfer', mode: 'corner', id: 'k1', d: 2 }, { type: 'chamfer', mode: 'corner', id: 'k2', three: true, d: 2, d2: 3, d3: 4 }, { type: 'chamfer', mode: 'corner', id: 'k3', three: true, d: 2, d2: 0, d3: 4 }, { type: 'chamfer', mode: 'corner', id: 'k4', d: 0 }]) { call('sizeHandles', f, { corners }); call('sizeHandles', f, {}); }
const hframe = { n: [0, 0, 1], x: [1, 0, 0] };
for (const f of [{ type: 'hole', id: 'h1', kind: 'simple', d: 6, depth: 10 }, { type: 'hole', id: 'h2', kind: 'tapped', d: 6, depth: 10, reverse: true }, { type: 'hole', id: 'h3', kind: 'simple', d: 6, through: true }, { type: 'hole', id: 'h4', d: 0, depth: 0 }])
  for (const ax of [[{ o: [1, 2, 3] }], [], undefined, [{}]]) for (const fr of [hframe, null]) call('sizeHandles', f, { holeAxes: ax, frame: fr });
const shFaces = [{ name: 'a~sh1', at: [0, 0, 0], n: [0, 0, 1], area: 10 }, { name: 'b~sh1', at: [0, 0, 5], n: [0, 0, -1], area: 3 }, { name: 'c~sh1', at: [5, 0, 2], n: [1, 0, 0], area: 50 }, { name: 'd~sh2', at: [5, 0, 2], n: [1, 0, 0] }, { at: [1, 1, 1], n: [1, 0, 0], name: 'e~sh1', area: 0 }, { name: 'noat~sh1', n: [1, 0, 0] }];
for (const f of [{ type: 'shell', id: 'sh1', t: 2, faces: [{ at: [0, 0, 10] }] }, { type: 'shell', id: 'sh1', t: 2 }, { type: 'shell', id: 'sh2', t: 1, faces: [{ at: [0, 0, 0] }] }, { type: 'shell', id: 'sh3', t: 1 }, { type: 'shell', id: 'sh1', t: 0 }]) call('sizeHandles', f, { faces: shFaces });
const tri = (shift) => ({ positions: [0, 0, 0, 4, 0, 0, 0, 4, 0, 4, 4, 0].map((x, i) => x + (i % 3 === 2 ? shift : 0)), indices: [0, 1, 2, 1, 3, 2] });
const sheets = [{ feature: 'src', ...tri(0) }, { feature: 'os1', ...tri(2) }, { feature: 'os2', ...tri(-3) }, { feature: 'emp', positions: [], indices: [] }, { feature: 'same', ...tri(0) }];
for (const f of [{ type: 'offsetsurf', id: 'os1', sheet: 'src', d: 2 }, { type: 'offsetsurf', id: 'os2', sheet: 'src', d: -3 }, { type: 'offsetsurf', id: 'os1', sheet: 'src', d: 0 }, { type: 'offsetsurf', id: 'emp', sheet: 'src', d: 2 }, { type: 'offsetsurf', id: 'same', sheet: 'src', d: 2 }, { type: 'offsetsurf', id: 'os1', d: 2 }, { type: 'offsetsurf', id: 'zz', sheet: 'src', d: 2 }]) call('sizeHandles', f, { sheets });
call('sizeHandles', null, {}); call('sizeHandles', { type: 'box' }, {}); call('sizeHandles', { type: 'fillet', id: 'f', r: 1 });
// drags
const handles = [{ kind: 'extrude', base: [0, 0, 0], dir: [0, 0, 1], value: 5, scale: 1 }, { kind: 'extrude', base: [1, 2, 3], dir: [1, 0, 0], value: 8, scale: 2, step: 1 }, { kind: 'offset', base: [1, 2, 3], dir: [0, 1, 0], value: -4, step: 0.5 }, { kind: 'way', base: [0, 0, 0], dir: [1, 1, 0], value: 2 }, { kind: 'copy', base: [0, 0, 0], dir: [1, 1, 0], value: 2 },
  { kind: 'draft', base: [1, 1, 1], dir: [0, 0, 1], value: 5 }, { kind: 'size', base: [1, 1, 1], dir: [0, 0, 1], value: 5, gain: 2, step: 0.5, min: 0.5, max: 100 }, { kind: 'size', base: [1, 1, 1], dir: [0, 0, 1], value: 5, gain: 1, step: 1, min: 2, max: 1000, integer: true, unit: '' }, { kind: 'script', base: [3, 3, 3], step: 0.25 }, { kind: 'copyturn', base: [1, 0, 0], step: 1, unit: '°' },
  { kind: 'revolve', axis: { o: [0, 0, 0], d: [0, 0, 1] }, start: [5, 0, 0], value: 90 }, { kind: 'revolve', axis: { o: [1, 1, 0], d: [0, 1, 0] }, start: [5, 1, 2], value: 45 }, { kind: 'size', base: [0, 0, 0], dir: [1, 0, 0], value: 1 }];
for (const h of handles) { call('handleTip', h); call('handleTip', h, 30); call('handleTip', h, -2.5); }
for (const h of handles) for (const [v0, t0, t] of [[5, 0, 3], [5, 2, -4], [0.3, 1, 1.07], [100, 0, 0.001], [-4, 1, 2.2], [5, 0, NaN]]) { call('dragSize', h, v0, t0, t); call('dragExtrude', h, v0, t0, t); call('dragOffset', h, v0, t0, t); }
for (const h of handles.slice(0, 1)) for (const [v0, t0, t, len] of [[5, 0, 3, 10], [5, 2, -4, 10], [-3, 1, 100, 4], [3, 0, 0, 0], [0.2, 0, 0.1, 100], [-0.2, 0, -0.1, 100]]) for (const free of [false, true, undefined]) call('dragDraft', h, v0, t0, t, len, free);
for (const [o, d, ro, rd] of [[[0, 0, 0], [0, 0, 1], [3, 0, 5], [0, 0, -1]], [[0, 0, 0], [1, 0, 0], [0, 3, 3], [0, 0, 1]], [[0, 0, 0], [1, 0, 0], [0, 3, 3], [1, 0, 0]], [[1, 2, 3], [0, 1, 1], [5, 5, 5], [-1, -1, -1]], [[0, 0, 0], [1, 0, 0], [0, 3, 3], [1, 1e-12, 0]], [[0, 0, 0], [0, 0, 0], [0, 3, 3], [1, 0, 0]]]) call('axisParam', o, d, ro, rd);
for (const h of handles.filter((x) => x.kind === 'revolve')) for (const [v0, ro, rd, prev] of [[90, [0, 5, 10], [0, 0, -1], undefined], [90, [0, -5, 10], [0, 0, -1], 350], [90, [-5, 5, 10], [0, 0, -1], 10], [30, [3, 1, 10], [0, 0, -1], 30], [30, [3, 1, 0], [1, 0, 0], 77], [30, [0, 0, 10], [0.01, 0, -1], 355], [60, [5, 0, 10], [0, 0, -1], 361]]) call('dragRevolve', h, v0, ro, rd, prev);
for (const v of [0, 0.5, 1, 2.5, 3, 9.99, 10, 25, 150, 1000, 12345, -25, -0.5, 0.0001, NaN, 1e-9]) call('niceStep', v);
for (const [p, o, d, deg] of [[[1, 0, 0], [0, 0, 0], [0, 0, 1], 90], [[1, 2, 3], [1, 1, 1], [0, 1, 0], 30], [[0, 0, 5], [0, 0, 0], [1, 0, 0], -45], [[1, 0, 0], [0, 0, 0], [0, 0, 1], 0], [[3, 4, 5], [1, 2, 3], [0.6, 0, 0.8], 123.4]]) call('turn', p, { o, d }, deg);
// wheel
const wh = [...handles, { kind: 'size', integer: true, step: 0.5 }, { kind: 'size', integer: true, step: 3 }, { kind: 'size', step: 0, value: 3 }, { kind: 'x', unit: '°', step: 2 }, { kind: 'script', step: 0.5 }, { kind: 'size', step: 1, min: 2, max: 9 }, { kind: 'revolve', step: 1, value: 50 }, { kind: 'draft', step: 1 }, { kind: 'offset', step: 2 }, { kind: 'extrude', step: 2 }];
for (const h of wh) {
  for (const o of [{}, { shift: true }, { ctrl: true }, { shift: true, ctrl: true }, { lengthStep: 0.25 }, { angleStep: 5, shift: true }, { lengthStep: null, angleStep: null }, { lengthStep: 0, angleStep: 0 }]) call('wheelStep', h, 7.5, o);
  call('isAngleHandle', h);
  for (const [v, off] of [[5, 0], [5, 1], [5, -10], [5, 1e6], [0.2, -0.3], [-89, -5], [3.4, 0.2], [5, undefined]]) call('applyWheel', h, v, off);
}
for (const v of [null, 0, 0.001, 0.0005, 1000, 1001, 5, '5', NaN, true]) { call('isWheelLength', v); call('isWheelAngle', v); }
for (const e of [{ deltaY: 100 }, { deltaY: -100 }, { deltaY: 120, deltaMode: 0 }, { deltaY: -250 }, { deltaY: 3, deltaMode: 1 }, { deltaY: -3, deltaMode: 1 }, { deltaY: 1, deltaMode: 2 }, { deltaY: 30 }, { deltaY: -30 }, { deltaY: 0, deltaX: 100 }, { deltaX: -100 }, {}, { deltaY: 89 }, { deltaY: 90 }, { deltaY: 40, deltaMode: 1 }]) for (const acc of [0, 60, -60, 99, -99, 30]) call('wheelNotches', acc, e);
console.log(JSON.stringify({ calls }));
