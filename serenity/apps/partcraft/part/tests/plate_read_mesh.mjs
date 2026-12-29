// plate meshes for the plate-read oracle: outline polygon + holes, built in (u, v) and stood in XZ with +Y up.
const cross2 = (a, b, c) => (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
export const arc = (cx, cy, r, a0, a1, n) => Array.from({ length: n + 1 }, (_, i) => { const a = (a0 + (a1 - a0) * i / n) * Math.PI / 180; return [cx + r * Math.cos(a), cy + r * Math.sin(a)]; });
export const circle = (cx, cy, r, n = 32, a0 = 0) => Array.from({ length: n }, (_, i) => { const a = a0 + 2 * Math.PI * i / n; return [cx + r * Math.cos(a), cy + r * Math.sin(a)]; });
export function roundedRect(W, D, r, n = 8) {
  const X = W / 2, Y = D / 2, out = [];
  const corners = [[X - r, -Y + r, -90, 0], [X - r, Y - r, 0, 90], [-X + r, Y - r, 90, 180], [-X + r, -Y + r, 180, 270]];
  for (const [cx, cy, a0, a1] of corners) out.push(...arc(cx, cy, r, a0, a1, n));
  return out;
}
export function slot(x, y, len, w, n = 8) {
  const X = len / 2, r = w / 2;
  return [...arc(x + X, y, r, -90, 90, n), ...arc(x - X, y, r, 90, 270, n)];
}
const area = (p) => p.reduce((s, q, i) => { const r = p[(i + 1) % p.length]; return s + q[0] * r[1] - r[0] * q[1]; }, 0) / 2;
const segX = (a, b, c, d) => { const o1 = cross2(a, b, c), o2 = cross2(a, b, d), o3 = cross2(c, d, a), o4 = cross2(c, d, b); return o1 * o2 < -1e-12 && o3 * o4 < -1e-12; };
/** Triangles (index triples into V) of outer (CCW) with holes (each CCW; used CW). V gets all vertices. */
export function triangulate(outer, holes) {
  const V = []; const add = (p) => { V.push(p); return V.length - 1; };
  let poly = outer.map(add);
  const hs = holes.map((h) => h.slice().reverse().map(add)).sort((a, b) => Math.max(...b.map((i) => V[i][0])) - Math.max(...a.map((i) => V[i][0])));
  const edgesOf = (pl) => pl.map((i, k) => [i, pl[(k + 1) % pl.length]]);
  for (const h of hs) {
    let m = h[0]; for (const i of h) if (V[i][0] > V[m][0]) m = i;
    const all = [...edgesOf(poly), ...hs.filter((x) => x !== h && !x.merged).flatMap(edgesOf), ...edgesOf(h)];
    const cand = poly.map((i, k) => [i, k]).sort((a, b) => Math.hypot(V[a[0]][0] - V[m][0], V[a[0]][1] - V[m][1]) - Math.hypot(V[b[0]][0] - V[m][0], V[b[0]][1] - V[m][1]));
    let pick = null;
    for (const [i, k] of cand) {
      if (all.some(([a, b]) => a !== i && b !== i && a !== m && b !== m && segX(V[i], V[m], V[a], V[b]))) continue;
      pick = [i, k]; break;
    }
    const [i, k] = pick, hk = h.indexOf(m), rot = [...h.slice(hk), ...h.slice(0, hk)];
    poly = [...poly.slice(0, k + 1), ...rot, m, i, ...poly.slice(k + 1)];
    h.merged = true;
  }
  const tris = []; let guard = 0;
  while (poly.length > 3 && guard++ < 100000) {
    let cut = false;
    for (let k = 0; k < poly.length; k++) {
      const a = poly[(k + poly.length - 1) % poly.length], b = poly[k], c = poly[(k + 1) % poly.length];
      if (cross2(V[a], V[b], V[c]) <= 1e-12) continue;
      const inside = poly.some((q) => q !== a && q !== b && q !== c && !(V[q][0] === V[a][0] && V[q][1] === V[a][1]) && !(V[q][0] === V[b][0] && V[q][1] === V[b][1]) && !(V[q][0] === V[c][0] && V[q][1] === V[c][1]) && cross2(V[a], V[b], V[q]) >= -1e-12 && cross2(V[b], V[c], V[q]) >= -1e-12 && cross2(V[c], V[a], V[q]) >= -1e-12);
      if (inside) continue;
      tris.push([a, b, c]); poly.splice(k, 1); cut = true; break;
    }
    if (!cut) { tris.push(...[...Array(poly.length - 2)].map((_, i) => [poly[0], poly[i + 1], poly[i + 2]])); break; }
  }
  if (poly.length === 3) tris.push([poly[0], poly[1], poly[2]]);
  return { V, tris };
}
/**
 * spec = { outline: [[u,v]..] CCW, T, holes: [{ x, y, d, n?, kind: 'simple'|'cbore'|'csink', cboreD, cboreDepth, csinkD, csinkAngle, side: 1|-1, depth|undefined (through) }] }
 * → { positions: Float64Array, indices: Uint32Array }: u → x, v → -z, height → y.
 */
export function plateMesh(spec) {
  const P = [], I = [], T = spec.T, key = new Map();
  const vid = (u, v, h) => { const k = u + ',' + v + ',' + h; let i = key.get(k); if (i === undefined) { i = P.length / 3; key.set(k, i); P.push(u, h, -v); } return i; };
  const tri = (a, b, c, want) => {   // want = outward normal in (x,y,z); flip when the winding disagrees
    const p = (i) => [P[3 * i], P[3 * i + 1], P[3 * i + 2]];
    const A = p(a), B = p(b), C = p(c), e1 = B.map((x, i) => x - A[i]), e2 = C.map((x, i) => x - A[i]);
    const n = [e1[1] * e2[2] - e1[2] * e2[1], e1[2] * e2[0] - e1[0] * e2[2], e1[0] * e2[1] - e1[1] * e2[0]];
    if (n[0] * want[0] + n[1] * want[1] + n[2] * want[2] < 0) I.push(a, c, b); else I.push(a, b, c);
  };
  const ring = (poly, h) => poly.map(([u, v]) => vid(u, v, h));
  // a wall strip along a CCW loop of a hole (the solid is outside it): the normal points into the hole centre; outer loops: outward
  const wall = (poly, h0, h1, inward) => {
    const a = ring(poly, h0), b = ring(poly, h1), n = poly.length;
    for (let i = 0; i < n; i++) {
      const j = (i + 1) % n, du = poly[j][0] - poly[i][0], dv = poly[j][1] - poly[i][1];
      const o = inward ? [-dv, 0, du] : [dv, 0, -du];   // (u,v) normal (-dv, du) is left; map v -> -z
      const w = [o[0], 0, -o[2] * -1];
      const want = inward ? [-dv, 0, -du] : [dv, 0, du];
      void w;
      tri(a[i], a[j], b[j], want); tri(a[i], b[j], b[i], want);
    }
  };
  const strip = (inner, outer, hIn, hOut, want) => {   // annulus or cone between two equal-count circles
    const a = ring(inner, hIn), b = ring(outer, hOut), n = inner.length;
    for (let i = 0; i < n; i++) { const j = (i + 1) % n; tri(a[i], a[j], b[j], want(i)); tri(a[i], b[j], b[i], want(i)); }
  };
  const fan = (poly, h, want) => { const c = vid(poly.reduce((s, q) => s + q[0], 0) / poly.length, poly.reduce((s, q) => s + q[1], 0) / poly.length, h), r = ring(poly, h); for (let i = 0; i < r.length; i++) tri(c, r[i], r[(i + 1) % r.length], want); };
  const top = [], bottom = [];
  for (const h of spec.holes || []) {
    const n = h.n || 32, bore = circle(h.x, h.y, h.d / 2, n, h.a0 || 0), up = h.side >= 0;
    const mouth = h.kind === 'cbore' ? circle(h.x, h.y, h.cboreD / 2, n, h.a0 || 0) : h.kind === 'csink' ? circle(h.x, h.y, h.csinkD / 2, n, h.a0 || 0) : bore;
    const faceH = up ? T : 0, dir = up ? 1 : -1;   // the face the hole opens on, and which way is into the part
    (up ? top : bottom).push(mouth);
    const through = h.depth === undefined;
    const far = through ? (up ? 0 : T) : faceH - dir * h.depth;
    if (h.kind === 'cbore') {
      const floor = faceH - dir * h.cboreDepth;
      wall(mouth, faceH, floor, true);
      strip(bore, mouth, floor, floor, () => [0, dir, 0]);
      wall(bore, floor, far, true);
    } else if (h.kind === 'csink') {
      const hc = (h.csinkD - h.d) / 2 / Math.tan(h.csinkAngle * Math.PI / 360), floor = faceH - dir * hc;
      strip(bore, mouth, floor, faceH, (i) => { const a = Math.atan2(bore[i][1] - h.y, bore[i][0] - h.x); return [-Math.cos(a), dir, Math.sin(a)]; });
      wall(bore, floor, far, true);
    } else wall(bore, faceH, far, true);
    if (!through) fan(bore, far, [0, dir, 0]);
    else (up ? bottom : top).push(bore);
  }
  const ex = (loops, h, y) => { const { V, tris } = triangulate(spec.outline, loops); for (const [a, b, c] of tris) tri(vid(V[a][0], V[a][1], h), vid(V[b][0], V[b][1], h), vid(V[c][0], V[c][1], h), [0, y, 0]); };
  // through holes appear in both faces' hole lists once: top gets mouth (up side) or bore (from bottom); bottom the other
  for (const w of spec.windows || []) { top.push(w); bottom.push(w); wall(w, 0, T, true); }
  wall(spec.outline, 0, T, false);
  ex(top, T, 1); ex(bottom, 0, -1);
  return { positions: Float64Array.from(P), indices: Uint32Array.from(I) };
}
