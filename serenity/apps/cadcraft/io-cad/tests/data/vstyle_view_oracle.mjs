// node vstyle_view_oracle.mjs > vstyle_view_oracle.json
// Runs app/vstyle-view.js (CadCraft 0.17.0): screenDash, edgeInfo, edgePoints, eyeTest, camKey, lineMesh's buffers, lineMaterial's and
// faceMaterial's settings. The module imports three.js, which is not part of the source tree: a loader hook gives it a small stand-in
// (Vector3, Matrix4, Color, BufferGeometry, materials that keep what they were given) and appends an export line for the functions
// the module keeps to itself.
import { register } from 'node:module';
const A = process.env.CC_APP || 'cadcraft-0.17.0/app';
const stub = `
export const DoubleSide = 2, BackSide = 1, GreaterDepth = 'greater', LessEqualDepth = 'lequal';
export class Color { constructor(c) { this.c = c; } }
export class Vector2 { constructor(x, y) { this.x = x; this.y = y; } set(x, y) { this.x = x; this.y = y; return this; } }
export class Vector4 {}
export class Vector3 {
  constructor(x = 0, y = 0, z = 0) { this.x = x; this.y = y; this.z = z; }
  applyMatrix4(m) { const e = m.elements, x = this.x, y = this.y, z = this.z, w = 1 / (e[3] * x + e[7] * y + e[11] * z + e[15]);
    this.x = (e[0] * x + e[4] * y + e[8] * z + e[12]) * w; this.y = (e[1] * x + e[5] * y + e[9] * z + e[13]) * w; this.z = (e[2] * x + e[6] * y + e[10] * z + e[14]) * w; return this; }
  transformDirection(m) { const e = m.elements, x = this.x, y = this.y, z = this.z;
    this.x = e[0] * x + e[4] * y + e[8] * z; this.y = e[1] * x + e[5] * y + e[9] * z; this.z = e[2] * x + e[6] * y + e[10] * z;
    const l = Math.sqrt(this.x * this.x + this.y * this.y + this.z * this.z) || 1; this.x /= l; this.y /= l; this.z /= l; return this; }
}
export class Matrix4 {
  constructor(el) { this.elements = el ? el.slice() : [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1]; }
  clone() { return new Matrix4(this.elements); }
  invert() { const te = this.elements, n11 = te[0], n21 = te[1], n31 = te[2], n41 = te[3], n12 = te[4], n22 = te[5], n32 = te[6], n42 = te[7], n13 = te[8], n23 = te[9], n33 = te[10], n43 = te[11], n14 = te[12], n24 = te[13], n34 = te[14], n44 = te[15],
    t11 = n23 * n34 * n42 - n24 * n33 * n42 + n24 * n32 * n43 - n22 * n34 * n43 - n23 * n32 * n44 + n22 * n33 * n44,
    t12 = n14 * n33 * n42 - n13 * n34 * n42 - n14 * n32 * n43 + n12 * n34 * n43 + n13 * n32 * n44 - n12 * n33 * n44,
    t13 = n13 * n24 * n42 - n14 * n23 * n42 + n14 * n22 * n43 - n12 * n24 * n43 - n13 * n22 * n44 + n12 * n23 * n44,
    t14 = n14 * n23 * n32 - n13 * n24 * n32 - n14 * n22 * n33 + n12 * n24 * n33 + n13 * n22 * n34 - n12 * n23 * n34;
    const det = n11 * t11 + n21 * t12 + n31 * t13 + n41 * t14;
    if (det === 0) { this.elements = new Array(16).fill(0); return this; }
    const d = 1 / det;
    te[0] = t11 * d;
    te[1] = (n24 * n33 * n41 - n23 * n34 * n41 - n24 * n31 * n43 + n21 * n34 * n43 + n23 * n31 * n44 - n21 * n33 * n44) * d;
    te[2] = (n22 * n34 * n41 - n24 * n32 * n41 + n24 * n31 * n42 - n21 * n34 * n42 - n22 * n31 * n44 + n21 * n32 * n44) * d;
    te[3] = (n23 * n32 * n41 - n22 * n33 * n41 - n23 * n31 * n42 + n21 * n33 * n42 + n22 * n31 * n43 - n21 * n32 * n43) * d;
    te[4] = t12 * d;
    te[5] = (n13 * n34 * n41 - n14 * n33 * n41 + n14 * n31 * n43 - n11 * n34 * n43 - n13 * n31 * n44 + n11 * n33 * n44) * d;
    te[6] = (n14 * n32 * n41 - n12 * n34 * n41 - n14 * n31 * n42 + n11 * n34 * n42 + n12 * n31 * n44 - n11 * n32 * n44) * d;
    te[7] = (n12 * n33 * n41 - n13 * n32 * n41 + n13 * n31 * n42 - n11 * n33 * n42 - n12 * n31 * n43 + n11 * n32 * n43) * d;
    te[8] = t13 * d;
    te[9] = (n14 * n23 * n41 - n13 * n24 * n41 - n14 * n21 * n43 + n11 * n24 * n43 + n13 * n21 * n44 - n11 * n23 * n44) * d;
    te[10] = (n12 * n24 * n41 - n14 * n22 * n41 + n14 * n21 * n42 - n11 * n24 * n42 - n12 * n21 * n44 + n11 * n22 * n44) * d;
    te[11] = (n13 * n22 * n41 - n12 * n23 * n41 - n13 * n21 * n42 + n11 * n23 * n42 + n12 * n21 * n43 - n11 * n22 * n43) * d;
    te[12] = t14 * d;
    te[13] = (n13 * n24 * n31 - n14 * n23 * n31 + n14 * n21 * n33 - n11 * n24 * n33 - n13 * n21 * n34 + n11 * n23 * n34) * d;
    te[14] = (n14 * n22 * n31 - n12 * n24 * n31 - n14 * n21 * n32 + n11 * n24 * n32 + n12 * n21 * n34 - n11 * n22 * n34) * d;
    te[15] = (n12 * n23 * n31 - n13 * n22 * n31 + n13 * n21 * n32 - n11 * n23 * n32 - n12 * n21 * n33 + n11 * n22 * n33) * d;
    return this; }
}
export class BufferAttribute { constructor(a, n) { this.array = a; this.n = n; } }
export class BufferGeometry { constructor() { this.attributes = {}; } setAttribute(k, a) { this.attributes[k] = a; } }
export class Mesh { constructor(g, m) { this.geometry = g; this.material = m; this.userData = {}; } }
export class ShaderMaterial { constructor(o) { Object.assign(this, o); this.kind = 'shader'; } }
export class MeshBasicMaterial { constructor(o) { Object.assign(this, o); this.kind = 'basic'; } }
export class MeshLambertMaterial { constructor(o) { Object.assign(this, o); this.kind = 'lambert'; } }
`;
const hooks = `
const stub = ${JSON.stringify(stub)};
export async function resolve(spec, ctx, next) { if (spec === 'three') return { url: 'data:text/javascript,' + encodeURIComponent(stub), shortCircuit: true }; return next(spec, ctx); }
export async function load(url, ctx, next) {
  const r = await next(url, ctx);
  if (url.endsWith('/vstyle-view.js')) r.source = String(r.source) + '\\nexport { edgeInfo, edgePoints, eyeTest, lineMesh, lineMaterial, faceMaterial, camKey };';
  return r;
}`;
register('data:text/javascript,' + encodeURIComponent(hooks));
const V = await import(A + '/vstyle-view.js');
const THREE = await import('three');
const out = {};
const num = (v) => (Number.isFinite(v) ? v : String(v));
// --- screenDash (through the document's own linetypes and the standard ones)
const lts = new Map([['MYDASH', { name: 'MYDASH', pattern: [12, -6] }], ['LONG', { name: 'LONG', pattern: [100, -10, 0, -10, 1, -1] }], ['BAD', { name: 'BAD', pattern: [1] }], ['ALLPOS', { name: 'ALLPOS', pattern: [1, 2] }],
  ['TINY', { name: 'TINY', pattern: [0.001, -0.001, 0.002, -0.002] }], ['NINE', { name: 'NINE', pattern: [1, -1, 1, -1, 1, -1, 1, -1, 1, -1] }], ['ODD', { name: 'ODD', pattern: [3, -1, 2] }], ['NEGFIRST', { name: 'NEGFIRST', pattern: [-2, 3, -1] }],
  ['TWOON', { name: 'TWOON', pattern: [2, 3, -1, -4] }], ['ZEROS', { name: 'ZEROS', pattern: [0, -5, 0, -5] }], ['NAN', { name: 'NAN', pattern: [1, NaN, -1] }]]);
const doc = { linetypes: lts, meta: {} };
const names = ['Continuous', 'ByLayer', 'ByBlock', 'MYDASH', 'mydash', 'LONG', 'BAD', 'ALLPOS', 'TINY', 'NINE', 'ODD', 'NEGFIRST', 'TWOON', 'ZEROS', 'NAN', 'DASHED', 'HIDDEN', 'CENTER', 'none', '', undefined, 'PHANTOM', 'DOT'];
const { patternOf } = await import(A + '/linetypes.js');
out.dash = names.map((n) => ({ name: n ?? null, pattern: JSON.parse(JSON.stringify(patternOf(doc, n) ?? null, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? String(x) : x))), r: V.screenDash(doc, n) }));
// --- edgeInfo / edgePoints on a definition
const defs = [];
const mkdef = (verts, edges, faces) => ({ verts: new Map(verts), edges: new Map(edges), faces: new Map(faces) });
const cube = [[1, [0, 0, 0]], [2, [10, 0, 0]], [3, [10, 10, 0]], [4, [0, 10, 0]], [5, [0, 0, 10]], [6, [10, 0, 10]], [7, [10, 10, 10]], [8, [0, 10, 10]]];
const cubeEdges = [[1, { a: 1, b: 2 }], [2, { a: 2, b: 3 }], [3, { a: 3, b: 4 }], [4, { a: 4, b: 1 }], [5, { a: 5, b: 6 }], [6, { a: 6, b: 7 }], [7, { a: 7, b: 8 }], [8, { a: 8, b: 5 }], [9, { a: 1, b: 5 }], [10, { a: 2, b: 6 }], [11, { a: 3, b: 7 }], [12, { a: 4, b: 8 }],
  [13, { a: 1, b: 3, soft: true }], [14, { a: 9, b: 2, hidden: true }], [15, { a: 3, b: 2 }]];
const cubeFaces = [[1, { loops: [[1, 4, 3, 2]] }], [2, { loops: [[5, 6, 7, 8]] }], [3, { loops: [[1, 2, 6, 5]] }], [4, { loops: [[2, 3, 7, 6]] }], [5, { loops: [[3, 4, 8, 7]] }], [6, { loops: [[4, 1, 5, 8]] }]];
defs.push({ name: 'cube', def: mkdef(cube, cubeEdges, cubeFaces) });
defs.push({ name: 'open', def: mkdef(cube.slice(0, 4), cubeEdges.slice(0, 4).concat([[5, { a: 1, b: 3, soft: true }], [6, { a: 1, b: 3 }]]), [[1, { loops: [[1, 2, 3, 4]] }], [2, { loops: [[1, 2, 3], [1, 3, 4]] }]]) });
defs.push({ name: 'empty', def: mkdef([], [], []) });
defs.push({ name: 'curved', def: mkdef([[10, [0, 0, 0]], [11, [1, 0, 0]], [12, [1, 1, 0]], [13, [0, 1, 0.5]]], [[1, { a: 10, b: 11 }], [2, { a: 11, b: 12, soft: true }], [3, { a: 12, b: 13 }], [4, { a: 13, b: 10 }], [5, { a: 10, b: 12, soft: true }]], [[1, { loops: [[10, 11, 12]] }], [2, { loops: [[10, 12, 13]] }]]) });
const wants = [{ creases: true }, { facets: true }, { outline: true }, { creases: true, facets: true }, { outline: true, facets: true }, { outline: true, creases: true, facets: true }, {}];
const eyes = [{ name: 'allSeen', f: () => true }, { name: 'zUp', f: (at, n) => n[2] > 0 }, { name: 'xPlus', f: (at, n) => n[0] > 0 }, { name: 'none', f: () => false }];
out.edges = defs.map(({ name, def }) => {
  const info = V.edgeInfo(def);
  return { name, def: { verts: [...def.verts], edges: [...def.edges].map(([k, e]) => [k, { a: e.a, b: e.b, soft: !!e.soft, hidden: !!e.hidden }]), faces: [...def.faces] }, info: JSON.parse(JSON.stringify(info, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? String(x) : x))),
    points: wants.map((w) => ({ w, eyes: eyes.map((e) => ({ name: e.name, r: V.edgePoints(info, w, e.f) })) })) };
});
// --- eyeTest and camKey
const mats = [
  [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1], [2, 0, 0, 0, 0, 2, 0, 0, 0, 0, 2, 0, 5, 6, 7, 1], [0, 1, 0, 0, -1, 0, 0, 0, 0, 0, 1, 0, 3, -4, 1, 1],
  [0.8, 0.6, 0, 0, -0.6, 0.8, 0, 0, 0, 0, 1, 0, 10, 20, 30, 1], [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0], [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1], [1, 0, 0, 0, 0, -1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1],
];
const cams = [{ persp: true, eye: [30, -40, 50], target: [0, 0, 0] }, { persp: false, eye: [30, -40, 50], target: [0, 0, 0] }, { persp: false, eye: [0, 0, 5], target: [0, 0, 0] }, { persp: true, eye: [0, 0, 5], target: [0, 0, 0] }, { persp: false, eye: [1, 1, 1], target: [1, 1, 1] }, { persp: undefined, eye: [1, 2, 3], target: [4, 5, 6] }];
const normals = [[0, 0, 1], [0, 0, -1], [1, 0, 0], [0, 1, 0], [0.6, 0.8, 0], [1e-10, 0, 0], [0, 0, 0]];
const ats = [[0, 0, 0], [5, 5, 5], [-100, 3, 8]];
out.eye = [];
for (const m of mats) for (const cam of cams) {
  const group = { updateWorldMatrix() {}, matrixWorld: new THREE.Matrix4(m) };
  const test = V.eyeTest({ cam }, group);
  const r = [];
  for (const at of ats) for (const n of normals) r.push(!!test(at, n));
  out.eye.push({ m, cam: JSON.parse(JSON.stringify(cam)), r });
}
out.camKey = cams.map((cam) => ({ cam: JSON.parse(JSON.stringify(cam)), r: V.camKey({ cam }) })).concat([{ cam: { persp: true, eye: [0.1 + 0.2, 1e21, -0], target: [1e-7, 123456789012345680000, 5e-324] }, r: V.camKey({ cam: { persp: true, eye: [0.1 + 0.2, 1e21, -0], target: [1e-7, 123456789012345680000, 5e-324] } }) }]);
// --- lineMesh buffers
const pts = [[0, 0, 0, 1, 2, 3], [0.1, 0.2, 0.3, 1e10, -2.5, 3.75, 7, 8, 9, 1 / 3, 2 / 3, 1], []];
out.mesh = pts.map((p) => {
  const mesh = V.lineMesh({ w: 100 }, p, {}, 2, 5);
  const a = mesh.geometry.attributes;
  return { pts: p, pos: Array.from(a.position.array), other: Array.from(a.other.array), corner: Array.from(a.corner.array), order: mesh.renderOrder, noCover: mesh.userData.noCover, vstyle: mesh.userData.vstyle, frustumCulled: mesh.frustumCulled };
});
// --- lineMaterial / faceMaterial
const view = { clip: ['clip'] };
out.lineMat = [];
for (const pattern of [[], [4, 2], [1, 2, 3, 4, 5, 6, 7, 8], [0.5], [0, 0]]) for (const hidden of [false, true]) {
  const m = V.lineMaterial(view, '#112233', 1.5, pattern, hidden);
  out.lineMat.push({ pattern, hidden, r: { dash: m.uniforms.dash.value, count: m.uniforms.count.value, period: m.uniforms.period.value, bias: m.uniforms.bias.value, width: m.uniforms.width.value, depth: m.depthFunc, color: m.uniforms.color.value.c, transparent: m.transparent, depthWrite: m.depthWrite, clipping: m.clipping, side: m.side } });
}
out.faceMat = [];
for (const faces of ['shaded', 'flat', 'coolwarm', 'none', 'other']) for (const light of [true, false]) for (const opacity of [1, 0.5, 0]) for (const vertex of [false, true]) {
  const r = { faces, light, opacity };
  const m = V.faceMaterial(view, r, '#abcdef', vertex);
  out.faceMat.push({ r, vertex, m: { kind: m.kind, vertexColors: m.vertexColors, side: m.side, transparent: m.transparent, opacity: m.opacity, depthWrite: m.depthWrite, color: m.color ? m.color.c : null, key: m.customProgramCacheKey ? m.customProgramCacheKey() : null, compile: !!m.onBeforeCompile, polygonOffset: m.polygonOffset, factor: m.polygonOffsetFactor, units: m.polygonOffsetUnits, clipShadows: m.clipShadows } });
}
process.stdout.write(JSON.stringify(out));
