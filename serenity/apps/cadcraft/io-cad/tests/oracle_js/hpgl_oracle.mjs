// Oracle for cvt2d/hpgl.js with cvt2d/svg.js (0.17.0): readHpgl(bytes) on HP-GL / HP-GL/2 plots (moves, scaling, arcs, circles,
// rectangles, wedges, polygon mode, pens and palettes, labels, PCL / PJL wrappers, PE polyline encoding in 64 and 32 bit modes, hostile
// text and numbers, and 160 seeded random programs). Output: JSON [{ name, src (Latin-1 text), out: { svg, notes, stats, empty } | { error } }].
// usage: JSAPP=<folder holding the 0.17.0 app/> node hpgl_oracle.mjs > ../data/hpgl_oracle.json   (default folder: ./app's parent)
import { pathToFileURL } from 'node:url';
import path from 'node:path';
const app = process.env.JSAPP || '.';
const { readHpgl } = await import(pathToFileURL(path.resolve(app, 'app/cvt2d/hpgl.js')).href);
const cases = [];
const latin = (s) => Uint8Array.from(s, (c) => c.charCodeAt(0) & 255);
const run = (name, src) => {
  let out;
  try { const r = readHpgl(latin(src)); out = { svg: r.svg, notes: r.notes, stats: r.stats, empty: r.empty }; } catch (e) { out = { error: e.message }; }
  cases.push({ name, src, out });
};
const ESC = '\x1b';
// PE encoding (published): a value is folded to sign-in-bit-0, then written in 6-bit (base 64) or 5-bit (base 32) groups, low first
const peNum = (n, base = 64) => {
  let v = n < 0 ? -n * 2 + 1 : n * 2; const bits = base === 32 ? 5 : 6, mod = 2 ** bits; let s = '';
  for (;;) {
    const d = v % mod; v = Math.floor(v / mod);
    const last = v === 0;
    s += String.fromCharCode(base === 32 ? (last ? 95 + d : 63 + d) : (last ? 191 + d : 63 + d));
    if (last) break;
  }
  return s;
};
const pe = (pts, base = 64, pre = '') => 'PE' + pre + pts.map(([x, y]) => peNum(x, base) + peNum(y, base)).join('') + ';';
const L = [
  ['empty', ''], ['only IN', 'IN;'], ['line', 'IN;SP1;PU0,0;PD1000,0,1000,500;PU;'], ['plain no semicolons', 'IN;SP1PU0,0PD1000,1000PU2000,0PD3000,500'],
  ['two pens', 'IN;SP1;PU0,0;PD100,0;SP2;PU0,100;PD100,100;SP3;PU0,200;PD100,200;'], ['pen 0 is 1', 'IN;SP0;PU0,0;PD100,100;'], ['SP none', 'IN;SP;PU0,0;PD100,100;'],
  ['pen big', 'IN;SP12;PU0,0;PD100,100;'], ['pen float', 'IN;SP2.6;PU0,0;PD100,100;'], ['pen NaN', 'IN;SP-;PU0,0;PD100,100;'], ['pen huge', 'IN;SP99999999999999999999;PU0,0;PD100,100;'],
  ['palette', 'IN;PC2,255,0,0;PC3,0,128,255;SP2;PU0,0;PD100,100;SP3;PU0,0;PD0,100;'], ['palette range', 'IN;CR0,100,0,100,0,100;PC1,100,50,0;SP1;PU0,0;PD100,100;'],
  ['palette CR zero', 'IN;CR0,0,0,0,0,0;PC1,100,50,0;SP1;PU0,0;PD100,100;'], ['palette bad', 'IN;PC1,x,0,0;SP1;PU0,0;PD100,100;'], ['palette NaN', 'IN;PC1,-,0,0;SP1;PU0,0;PD100,100;'], ['palette short', 'IN;PC1,1,2;SP1;PU0,0;PD100,100;'],
  ['relative', 'IN;PU100,100;PR;PD50,0,0,50,-50,0;PU;'], ['PA after PR', 'IN;PR;PU10,10;PA;PD100,100;'], ['PR odd count', 'IN;PR;PD10,10,5;'],
  ['PD without args', 'IN;PU5,5;PD;PD10,10;'], ['PD no args poly', 'IN;PM0;PU5,5;PD;PD10,10;PM2;FP;'],
  ['IP SC', 'IN;IP0,0,1000,1000;SC0,100,0,100;PU0,0;PD100,100;PU50,0;PD50,100;'], ['SC only', 'IN;SC0,10,0,10;PU1,1;PD9,9;'], ['SC degenerate', 'IN;SC5,5,0,10;PU1,1;PD9,9;'],
  ['SC then PR', 'IN;IP0,0,2000,2000;SC0,10,0,10;PU1,1;PR;PD2,2,2,0;'], ['SC reset by IN', 'IN;SC0,10,0,10;IN;PU1,1;PD9,9;'], ['IP short', 'IN;IP1,2;SC0,10,0,10;PU1,1;PD9,9;'],
  ['arc down', 'IN;SP1;PU1000,0;PD;AA0,0,90;'], ['arc down 2', 'IN;SP1;PU1000,0;PD;AA0,0,-90,10;'], ['arc up', 'IN;PU1000,0;AA0,0,90;PD2000,2000;'], ['arc relative', 'IN;PU1000,1000;PD;AR-500,0,180;PD1500,1500;'],
  ['arc full', 'IN;PU1000,0;PD;AA0,0,360;'], ['arc over', 'IN;PU1000,0;PD;AA0,0,720;'], ['arc chord', 'IN;PU1000,0;PD;AA0,0,90,30;'], ['arc chord 0', 'IN;PU1000,0;PD;AA0,0,90,0;'],
  ['arc center on pen', 'IN;PU1000,0;PD;AA1000,0,90;'], ['arc zero sweep', 'IN;PU1000,0;PD;AA0,0,0;'], ['arc NaN sweep', 'IN;PU1000,0;PD;AA0,0,.;'], ['arc NaN sweep up', 'IN;PU1000,0;AA0,0,.;PD5,5;'],
  ['arc short', 'IN;PU1000,0;PD;AA0,0;'], ['arc scaled', 'IN;IP0,0,1000,1000;SC0,10,0,10;PU9,5;PD;AA5,5,90;'],
  ['circle', 'IN;PU500,500;CI200;PU;'], ['circle pen 3', 'IN;SP3;PU500,500;CI200;'], ['circle zero', 'IN;PU500,500;CI0;'], ['circle neg', 'IN;PU500,500;CI-5;'], ['circle poly', 'IN;PM0;PU500,500;CI100;PM2;FP;'], ['circle poly edge', 'IN;PM0;PU500,500;CI100;PM2;EP;'],
  ['EA', 'IN;PU100,100;EA400,300;'], ['ER', 'IN;PU100,100;ER300,200;'], ['EA poly', 'IN;PM0;PU100,100;EA400,300;PM2;FP;'], ['RA', 'IN;PU100,100;RA400,300;'], ['RR', 'IN;SP2;PU100,100;RR300,200;'],
  ['EW', 'IN;PU500,500;EW200,0,90;'], ['WG', 'IN;PU500,500;WG200,0,90;'], ['EW short', 'IN;PU500,500;EW200,0;'], ['EW big sweep', 'IN;PU500,500;WG200,0,3600;'], ['WG negative', 'IN;PU500,500;WG200,90,-180;'],
  ['polygon', 'IN;SP2;PU0,0;PM0;PD1000,0,1000,1000,0,1000,0,0;PM2;FP;'], ['polygon edges', 'IN;PU0,0;PM0;PD1000,0,1000,1000,0,1000,0,0;PM2;EP;'],
  ['polygon two subs', 'IN;PU0,0;PM0;PD100,0,100,100;PM1;PU200,200;PD300,200,300,300;PM2;FP;'], ['polygon holes', 'IN;PM;PU0,0;PD1000,0,1000,1000,0,1000;PM1;PU250,250;PD750,250,750,750,250,750;PM2;FP;'],
  ['PM none', 'IN;PU0,0;PM2;PD100,100;'], ['FP empty', 'IN;FP;EP;'], ['PM3', 'IN;PM3;PU0,0;PD5,5;'],
  ['text counted', 'IN;SP1;PU0,0;LB hello\x03;PD100,100;'], ['text newline', 'IN;PU0,0;LB hello\nPD100,100;'], ['text with semicolon', 'IN;LBabc;def\x03PU0,0;PD5,5;'], ['text unclosed', 'IN;LBabc;PU0,0;PD5,5;'],
  ['text word', 'IN;XLB;PU0,0;PD5,5;'], ['text two', 'IN;LB1\x03LB2\x03PU0,0;PD5,5;'],
  ['PE absolute', 'IN;SP1;' + pe([[100, 100], [200, 50], [300, 200]], 64, '=')], ['PE relative', 'IN;SP1;PU0,0;' + pe([[100, 100], [100, -50], [-50, 20]])], ['PE up', 'IN;SP1;' + pe([[10, 10]], 64, '<') + pe([[50, 50], [20, 0]])],
  ['PE pen select', 'IN;SP1;PE:\x80' + peNum(1) + peNum(1) + ';'], ['PE seven bit', 'IN;SP1;' + pe([[100, 100], [20, 5]], 32, '7=')], ['PE frac', 'IN;SP1;PE>' + peNum(2) + '=' + peNum(40) + peNum(40) + peNum(8) + peNum(8) + ';'],
  ['PE junk', 'IN;PE!!!!;PU0,0;PD5,5;'], ['PE short', 'IN;PE=\xbf;'], ['PE odd', 'IN;PE' + peNum(5) + ';'], ['PE then commands', 'IN;PE' + peNum(5) + peNum(5) + 'PU0,0;PD9,9;'], ['PE large', 'IN;PE=' + peNum(1e9) + peNum(-1e9) + ';'],
  ['PE 4 mode', 'IN;PE4' + peNum(5) + peNum(5) + '6' + peNum(6) + peNum(6) + ';'], ['PE up relative', 'IN;PE<' + peNum(5) + peNum(5) + peNum(5) + peNum(5) + ';'],
  ['PCL wrapper', ESC + '%-12345X@PJL ENTER LANGUAGE=HPGL2\n' + ESC + 'E' + ESC + '%0B;IN;SP1;PU0,0;PD100,100;' + ESC + '%0A' + ESC + 'E' + ESC + '%-12345X'],
  ['PCL mid', ESC + '%1BIN;PU0,0;PD5,5;' + ESC + '%1A abc' + ESC + '%1BPU9,9;PD20,20;'], ['PCL leave end', ESC + '%1BIN;PU0,0;PD5,5;' + ESC + '%0Atrailing'], ['PCL X', ESC + '%1BIN;PU0,0;PD5,5;' + ESC + '%-12345Xjunk'],
  ['PCL esc seq', 'IN;' + ESC + '&l1O' + ESC + '*t300RPU0,0;PD5,5;'], ['PCL esc lower', 'IN;' + ESC + 'abc;PU0,0;PD5,5;'], ['PCL esc upper', 'IN;' + ESC + 'abC;PU0,0;PD5,5;'], ['PCL esc none', 'IN;' + ESC + ';PU0,0;PD5,5;'], ['PCL esc end', 'IN;PU0,0;PD5,5;' + ESC],
  ['PCL esc 0B', ESC + '%0BIN;PU0,0;PD5,5;'], ['PCL %B empty', ESC + '%BIN;PU0,0;PD5,5;'], ['PCL esc -', ESC + '%-1BIN;PU0,0;PD5,5;'],
  ['lowercase', 'in;sp1;pu0,0;pd5,5;'], ['mixed', 'In;Sp1;Pu0,0;Pd5,5;'], ['unknown', 'IN;ZZ1,2;QQ;PU0,0;PD5,5;'], ['separators', 'IN;PU0 0 PD 5 5;'], ['plus signs', 'IN;PU+5,+5;PD+10,-.5;'], ['numbers bad', 'IN;PU1.2.3,4;PD5,5;'],
  ['huge digits', 'IN;PU0,0;PD' + '9'.repeat(400) + ',5;'], ['negative huge', 'IN;PU0,0;PD-' + '9'.repeat(400) + ',5;'], ['float', 'IN;PU0.5,0.25;PD10.75,.5;'], ['exponent', 'IN;PU1e3,0;PD5,5;'],
  ['CRLF', 'IN;\r\nPU0,0;\r\nPD5,5;\r\n'], ['newlines only', 'IN\nSP1\nPU0,0\nPD5,5\n'], ['tabs', 'IN;\tPU0,0;\tPD\t5,5;'],
  ['high bytes', 'IN;\xa0\xff\x85PU0,0;PD5,5;'], ['nbsp', 'IN;PU0,0;PD\xa05,5;'], ['nel', 'IN;PU0,0;\x85PD5,5;'],
  ['only pen up', 'IN;PU0,0;PU5,5;PU;'], ['single point', 'IN;PU0,0;PD0,0;'], ['same points', 'IN;PU0,0;PD5,5,5,5,5,5;'], ['PU while down', 'IN;PU0,0;PD5,5;PU9,9;PD12,12;'],
  ['lines then arc', 'IN;PU0,0;PD100,0,100,100;AA0,100,90;PD0,0;'], ['rect poly stroke', 'IN;PM0;PU0,0;ER10,10;PM2;EP;'], ['many pens', 'IN;' + [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11].map((p) => `SP${p};PU${p * 10},0;PD${p * 10},50;`).join('')],
  ['pen 10 colour', 'IN;SP10;PU0,0;PD5,5;'], ['pen 20 colour', 'IN;SP20;PU0,0;PD5,5;'], ['pen 5 palette 1', 'IN;PC5,255,255,0;SP5;PU0,0;PD5,5;'], ['PC then NP', 'IN;PC1,300,-5,0;SP1;PU0,0;PD5,5;'],
];
for (const [n, s] of L) run(n, s);
// seeded random programs
let seed = 20261230;
const rnd = () => { seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0; return seed / 4294967296; };
const ri = (a, b) => a + Math.floor(rnd() * (b - a + 1));
const num = () => { const k = rnd(); return k < 0.7 ? String(ri(-500, 2000)) : k < 0.85 ? (rnd() * 100 - 20).toFixed(ri(0, 4)) : k < 0.95 ? String(ri(0, 20)) : ['-', '.', '+', '1e3', '0'][ri(0, 4)]; };
const list = (n) => Array.from({ length: n }, num).join(',');
const gens = [
  () => `PU${list(2)}`, () => `PD${list(2 * ri(1, 4))}`, () => `PA${list(2 * ri(1, 3))}`, () => `PR${list(2 * ri(1, 3))}`, () => `SP${ri(0, 6)}`, () => `PD`, () => `PU`,
  () => `AA${list(3)}`, () => `AR${list(3)},${ri(2, 30)}`, () => `CI${ri(1, 300)}`, () => `EA${list(2)}`, () => `ER${list(2)}`, () => `RA${list(2)}`, () => `RR${list(2)}`, () => `EW${ri(5, 200)},${ri(0, 360)},${ri(-400, 400)}`,
  () => `WG${ri(5, 200)},${ri(0, 360)},${ri(-400, 400)}`, () => `PM${ri(0, 2)}`, () => 'FP', () => 'EP', () => `IP${list(4)}`, () => `SC${list(4)}`, () => `PC${ri(1, 6)},${ri(0, 255)},${ri(0, 255)},${ri(0, 255)}`,
  () => `LB t${ri(0, 9)}\x03`, () => pe(Array.from({ length: ri(1, 4) }, () => [ri(-300, 300), ri(-300, 300)]), ri(0, 1) ? 64 : 32, ['', '=', '<', '7='][ri(0, 3)]).slice(0, -1), () => 'IN',
];
for (let i = 0; i < 160; i++) {
  const n = ri(2, 24); let s = ri(0, 4) === 0 ? ESC + '%1B' : '';
  for (let k = 0; k < n; k++) s += gens[ri(0, gens.length - 1)]() + (ri(0, 9) ? ';' : '');
  run('random ' + i, s);
}
console.log(JSON.stringify(cases));
