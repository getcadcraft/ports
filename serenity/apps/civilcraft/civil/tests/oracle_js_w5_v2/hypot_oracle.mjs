// node hypot_oracle.mjs > ../data/hypot2_oracle.json   (no app folder needed: Math.hypot is V8's)
// Pairs of numbers, 300 of them chosen so that V8's Math.hypot(a,b) is not the correctly rounded sqrt(a*a+b*b) (the case where
// Rust's f64::hypot differs), plus plain ones. Fixed LCG seed: the output is reproducible byte for byte.
let s = 12345;
const rnd = () => { s = (s * 1103515245 + 12345) % 2147483648; return s / 2147483648; };
const pairs = [[3, 4], [0, 0], [1e-200, 1e-200], [1e200, 1e200], [-3, 4], [0.6, 3.5497], [1.2, 3.4], [Infinity, NaN], [NaN, 2]];
let n = 0;
while (pairs.length < 300 && n++ < 1e6) {
  const a = Math.round(rnd() * 1e4) / 100, b = Math.round(rnd() * 1e4) / 100;
  const h = Math.hypot(a, b);
  // keep every pair where V8 and the plain correctly-rounded form disagree, and some that agree
  if (h !== Math.sqrt(a * a + b * b) || n % 20 === 0) pairs.push([a, b]);
}
const enc = (x) => (Number.isNaN(x) ? '$NaN' : x === Infinity ? '$Inf' : x === -Infinity ? '$-Inf' : x);
console.log(JSON.stringify(pairs.map(([a, b]) => ({ a: enc(a), b: enc(b), h: enc(Math.hypot(a, b)) }))));
