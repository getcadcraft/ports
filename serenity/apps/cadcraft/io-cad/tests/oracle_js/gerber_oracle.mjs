// Oracle for cvt2d/gerber.js (0.17.0): readGerber(bytes, fileName) on Gerber and Excellon programs (formats, apertures C R O P, macros with
// variables and arithmetic, tracks, arcs, regions, step and repeat, polarity, attributes, inch / metric, drill files with LZ / TZ / slots /
// routing, hostile text). Output JSON [{ name, file, src (Latin-1 text), out: { svg, notes, stats, empty } | { error } }].
// usage: node gerber_oracle.mjs <folder holding the 0.17.0 app/ folder> > gerber_oracle.json   (or env JSAPP)
import { pathToFileURL } from 'node:url';
import path from 'node:path';
const app = process.argv[2] || process.env.JSAPP || 'cadcraft-0.17.0';
const { readGerber } = await import(pathToFileURL(path.resolve(app, 'app/cvt2d/gerber.js')).href);
const cases = [];
const latin = (s) => Uint8Array.from(s, (c) => c.charCodeAt(0) & 255);
// a long drawing is kept as its length and an FNV-1a (32 bit) of its UTF-16 code units, to keep the data small
const fnv = (t) => { let h = 0x811c9dc5; for (let i = 0; i < t.length; i++) { h ^= t.charCodeAt(i); h = Math.imul(h, 0x01000193) >>> 0; } return h; };
const run = (name, src, file = 'x.gbr') => {
  let out;
  try { const r = readGerber(latin(src), file); out = { svg: r.svg, notes: r.notes, stats: r.stats, empty: r.empty }; if (r.svg.length > 20000) { out.svgLen = r.svg.length; out.svgFnv = fnv(r.svg); out.svg = null; } } catch (e) { out = { error: e.message }; }
  cases.push({ name, file, src, out });
};
const H = '%FSLAX24Y24*%\n%MOMM*%\n';
const G = (body, head = H) => head + body + '\nM02*\n';

run('plain track', G('%ADD10C,0.25*%\nD10*\nX10000Y10000D02*\nX50000Y10000D01*\nX50000Y40000D01*'));
run('track no width ap R', G('%ADD11R,0.5X0.3*%\nD11*\nX0Y0D02*\nX10000Y0D01*'));
run('inch units', G('%ADD10C,0.01*%\nD10*\nX0Y0D02*\nX10000Y10000D01*', '%FSLAX24Y24*%\n%MOIN*%\n'));
run('G70 G71', G('G70*\n%ADD10C,0.01*%\nD10*\nX0Y0D02*\nX10000Y10000D01*\nG71*\nX0Y0D02*\nX10000Y10000D01*'));
run('trailing zeros FS', G('%ADD10C,0.1*%\nD10*\nX1Y2D02*\nX5Y2D01*', '%FSTAX24Y24*%\n%MOMM*%\n'));
run('incremental', G('%ADD10C,0.1*%\nD10*\nX10000Y10000D02*\nX10000Y0D01*\nX0Y10000D01*', '%FSLIX24Y24*%\n%MOMM*%\n'));
run('G91 G90', G('%ADD10C,0.1*%\nD10*\nG91*\nX10000Y10000D02*\nX10000D01*\nG90*\nX0Y0D01*'));
run('flash C', G('%ADD10C,1.5*%\nD10*\nX10000Y10000D03*\nX20000Y10000D03*'));
run('flash C hole', G('%ADD10C,1.5X0.6*%\nD10*\nX10000Y10000D03*'));
run('flash R', G('%ADD10R,2X1*%\nD10*\nX10000Y10000D03*'));
run('flash R square', G('%ADD10R,2*%\nD10*\nX10000Y10000D03*'));
run('flash R hole', G('%ADD10R,2X1X0.5*%\nD10*\nX10000Y10000D03*'));
run('flash O wide', G('%ADD10O,3X1*%\nD10*\nX10000Y10000D03*'));
run('flash O tall', G('%ADD10O,1X3*%\nD10*\nX10000Y10000D03*'));
run('flash O round', G('%ADD10O,2*%\nD10*\nX10000Y10000D03*'));
run('flash P', G('%ADD10P,2X6X15*%\nD10*\nX10000Y10000D03*'));
run('flash P default', G('%ADD10P,2*%\nD10*\nX10000Y10000D03*'));
run('flash P hole', G('%ADD10P,2X5X0X0.5*%\nD10*\nX10000Y10000D03*'));
run('flash P 2 sides', G('%ADD10P,2X2*%\nD10*\nX10000Y10000D03*'));
run('flash no aperture', G('X10000Y10000D03*'));
run('flash unknown aperture', G('D55*\nX10000Y10000D03*'));
run('unknown aperture type', G('%ADD10Z,1*%\nD10*\nX10000Y10000D03*'));
run('ap no params', G('%ADD10C*%\nD10*\nX10000Y10000D03*'));
run('ap bad params', G('%ADD10C,abc*%\nD10*\nX10000Y10000D03*'));
run('ap two digit D', G('%ADD100C,1*%\nD100*\nX10000Y10000D03*'));
run('modal coordinates', G('%ADD10C,0.2*%\nD10*\nX10000Y10000D02*\nX20000D01*\nY20000D01*'));
run('D01 only', G('%ADD10C,0.2*%\nD10*\nX10000Y10000D02*\nD01*'));
run('bare coords draw', G('%ADD10C,0.2*%\nD10*\nX10000Y10000D02*\nX20000Y20000*'));
run('D1 forms', G('%ADD10C,0.2*%\nD10*\nX10000Y10000D2*\nX20000Y20000D1*\nX30000Y30000D03*'));
run('G01 prefix', G('%ADD10C,0.2*%\nD10*\nG01X10000Y10000D02*\nG1X20000Y20000D01*'));
run('G54 style', G('%ADD10C,0.2*%\nG54D10*\nX10000Y10000D02*\nX20000Y20000D01*'));
run('comment', G('G04 this is a comment*\n%ADD10C,0.2*%\nD10*\nX0Y0D02*\nX10000Y0D01*'));
run('M00 end', H + '%ADD10C,0.2*%\nD10*\nX0Y0D02*\nX10000Y0D01*\nM00*\nX0Y10000D01*\n');
run('no end', H + '%ADD10C,0.2*%\nD10*\nX0Y0D02*\nX10000Y0D01*');
run('CRLF', (G('%ADD10C,0.2*%\nD10*\nX0Y0D02*\nX10000Y0D01*')).replace(/\n/g, '\r\n'));
run('spaces in block', G('%ADD10C,0.2*%\nD10*\nX 10000 Y 10000 D02*\nX 20000 Y 10000 D01*'));
// arcs
const arcs = (g, mode, i, j, x, y, extra = '') => G(`%ADD10C,0.2*%\nD10*\n${mode}*\n${extra}X10000Y0D02*\n${g}X${x}Y${y}I${i}J${j}D01*`);
run('arc cw multi', arcs('G02', 'G75', 0, 0, 0, 10000, '').replace('G75*\n', 'G75*\n'));
run('arc cw quarter', G('%ADD10C,0.2*%\nD10*\nG75*\nX10000Y0D02*\nG02*\nX0Y-10000I-10000J0D01*'));
run('arc ccw quarter', G('%ADD10C,0.2*%\nD10*\nG75*\nX10000Y0D02*\nG03*\nX0Y10000I-10000J0D01*'));
run('arc cw big', G('%ADD10C,0.2*%\nD10*\nG75*\nX10000Y0D02*\nG02*\nX0Y10000I-10000J0D01*'));
run('arc full circle', G('%ADD10C,0.2*%\nD10*\nG75*\nX10000Y0D02*\nG03*\nX10000Y0I-10000J0D01*'));
run('arc full circle cw', G('%ADD10C,0.2*%\nD10*\nG75*\nX10000Y0D02*\nG02*\nX10000Y0I-10000J0D01*'));
run('arc single quadrant', G('%ADD10C,0.2*%\nD10*\nG74*\nX10000Y0D02*\nG03*\nX0Y10000I10000J0D01*'));
run('arc single quadrant cw', G('%ADD10C,0.2*%\nD10*\nG74*\nX10000Y0D02*\nG02*\nX0Y-10000I10000J0D01*'));
run('arc no I J', G('%ADD10C,0.2*%\nD10*\nG75*\nX10000Y0D02*\nG03*\nX0Y10000D01*'));
run('arc then line', G('%ADD10C,0.2*%\nD10*\nG75*\nX10000Y0D02*\nG03*\nX0Y10000I-10000J0D01*\nG01*\nX0Y20000D01*'));
run('arc inconsistent radius', G('%ADD10C,0.2*%\nD10*\nG75*\nX10000Y0D02*\nG03*\nX0Y9000I-10000J0D01*'));
run('arc inch', G('%ADD10C,0.01*%\nD10*\nG75*\nX10000Y0D02*\nG03*\nX0Y10000I-10000J0D01*', '%FSLAX24Y24*%\n%MOIN*%\n'));
// regions
run('region square', G('G36*\nX0Y0D02*\nG01*\nX10000Y0D01*\nX10000Y10000D01*\nX0Y10000D01*\nX0Y0D01*\nG37*'));
run('region two contours', G('G36*\nX0Y0D02*\nX30000Y0D01*\nX30000Y30000D01*\nX0Y30000D01*\nX0Y0D01*\nX10000Y10000D02*\nX20000Y10000D01*\nX20000Y20000D01*\nX10000Y20000D01*\nX10000Y10000D01*\nG37*'));
run('region with arc', G('%ADD10C,0.2*%\nD10*\nG75*\nG36*\nX10000Y0D02*\nG03*\nX-10000Y0I-10000J0D01*\nG01*\nX10000Y0D01*\nG37*'));
run('region empty', G('G36*\nG37*'));
run('region two points', G('G36*\nX0Y0D02*\nX10000Y0D01*\nG37*'));
run('region no move', G('G36*\nX10000Y0D01*\nX10000Y10000D01*\nX0Y10000D01*\nG37*'));
run('region unclosed', G('G36*\nX0Y0D02*\nX10000Y0D01*\nX10000Y10000D01*'));
run('region flash ignored', G('%ADD10C,1*%\nD10*\nG36*\nX0Y0D02*\nX10000Y0D01*\nX10000Y10000D01*\nX5000Y5000D03*\nG37*'));
// polarity
run('clear polarity', G('%ADD10C,1*%\nD10*\n%LPD*%\nX10000Y10000D03*\n%LPC*%\nX20000Y10000D03*\nX0Y0D02*\nX10000Y0D01*'));
run('clear region', G('%LPC*%\nG36*\nX0Y0D02*\nX10000Y0D01*\nX10000Y10000D01*\nG37*'));
// macros
const mac = (name, body, ap = 'M', apx = '') => G(`%AM${name}*\n${body}*%\n%ADD10${ap},${apx}*%\nD10*\nX10000Y10000D03*`);
run('macro circle', mac('CIR', '1,1,2,0,0,0', 'CIR', '1'));
run('macro circle rotate', mac('CIR', '1,1,2,1,1,45', 'CIR', '1'));
run('macro line 20', mac('LN', '20,1,0.5,0,0,3,1,30', 'LN'));
run('macro center line 21', mac('CL', '21,1,3,1,0,0,20', 'CL'));
run('macro lower left 22', mac('LL', '22,1,3,1,-1,-1,10', 'LL'));
run('macro outline 4', mac('OL', '4,1,3,0,0,2,0,2,2,0,0,0,0', 'OL'));
run('macro outline short', mac('OL', '4,1,3,0,0,2,0', 'OL'));
run('macro outline zero', mac('OL', '4,1,0,0,0', 'OL'));
run('macro polygon 5', mac('PG', '5,1,5,0,0,3,10', 'PG'));
run('macro polygon 2', mac('PG', '5,1,2,0,0,3,10', 'PG'));
run('macro moire 7', mac('TH', '7,0,0,4,3,0.3,2,0.2', 'TH'));
run('macro thermal', mac('TH', '7,1,1,4,3,0.3,2,0.2,45', 'TH'));
run('macro exposure off', mac('EX', '1,1,4,0,0,0*\n1,0,2,0,0,0', 'EX'));
run('macro variables', mac('VR', '$3=$1x2*\n1,1,$3,0,0,0*\n21,1,$1+$2,$2/2,0,0,0', 'VR', '1X2'));
run('macro nested expr', mac('VR', '$3=($1+$2)x(3-1)/4*\n1,1,$3-$1,0,0,0', 'VR', '1X2'));
run('macro unary minus', mac('VR', '1,1,-$1+3,-1,--2,0', 'VR', '1'));
run('macro div by zero', mac('VR', '1,1,3/0,0,0,0', 'VR'));
run('macro bad expr', mac('VR', '1,1,2abc,0,0,0', 'VR'));
run('macro comment', mac('VR', '0 a comment*\n1,1,2,0,0,0', 'VR'));
run('macro unknown primitive', mac('VR', '9,1,2,0,0,0', 'VR'));
run('macro missing', G('%ADD10NOPE,1*%\nD10*\nX10000Y10000D03*'));
run('macro two flashes', G('%AMA*\n1,1,1,0,0,0*%\n%AMB*\n21,1,2,1,0,0,0*%\n%ADD10A,0*%\n%ADD11B,0*%\nD10*\nX0Y0D03*\nD11*\nX10000Y0D03*'));
run('macro inch', G('%AMA*\n1,1,0.1,0,0,0*%\n%ADD10A,0*%\nD10*\nX10000Y0D03*', '%FSLAX24Y24*%\n%MOIN*%\n'));
run('macro proto name', G('%ADD10constructor,1*%\nD10*\nX10000Y10000D03*'));
run('macro var x lower', mac('VR', '$1=3*\n1,1,$1x2,0,0,0', 'VR'));
run('macro exp scientific', mac('VR', '1,1,1e1,0,0,0', 'VR'));
run('macro dot number', mac('VR', '1,1,.5,0,0,0', 'VR'));
// step and repeat
run('step repeat', G('%ADD10C,0.5*%\nD10*\n%SRX3Y2I10.0J5.0*%\nX0Y0D03*\nX1000Y1000D02*\nX3000Y1000D01*\n%SR*%\nX50000Y0D03*'));
run('step repeat nested close', G('%ADD10C,0.5*%\nD10*\n%SRX2Y2I5J5*%\nX0Y0D03*\n%SRX2Y1I20J0*%\nX1000Y0D03*\n%SR*%'));
run('step repeat only x', G('%ADD10C,0.5*%\nD10*\n%SRX3I2*%\nX0Y0D03*\n%SR*%'));
run('step repeat zero', G('%ADD10C,0.5*%\nD10*\n%SRX0Y0I2J2*%\nX0Y0D03*\n%SR*%'));
run('step repeat unclosed', G('%ADD10C,0.5*%\nD10*\n%SRX2Y2I2J2*%\nX0Y0D03*'));
run('step repeat inch', G('%ADD10C,0.05*%\nD10*\n%SRX2Y2I0.5J0.5*%\nX0Y0D03*\n%SR*%', '%FSLAX24Y24*%\n%MOIN*%\n'));
// layers and names
run('file function', G('%TF.FileFunction,Copper,L1,Top*%\n%ADD10C,0.2*%\nD10*\nX0Y0D02*\nX1000Y0D01*'));
run('file function silk', G('%TF.FileFunction,Legend,Top*%\n%ADD10C,0.2*%\nD10*\nX0Y0D02*\nX1000Y0D01*'));
run('file function mask', G('%TF.FileFunction,Soldermask,Top*%\n%ADD10C,0.2*%\nD10*\nX0Y0D02*\nX1000Y0D01*'));
run('file function paste', G('%TF.FileFunction,Paste,Top*%\n%ADD10C,0.2*%\nD10*\nX0Y0D02*\nX1000Y0D01*'));
run('file function profile', G('%TF.FileFunction,Profile,NP*%\n%ADD10C,0.2*%\nD10*\nX0Y0D02*\nX1000Y0D01*'));
for (const [ext, nm] of [['gtl', 'a.GTL'], ['gbl', 'a.gbl'], ['gto', 'a.gto'], ['gbo', 'a.gbo'], ['gts', 'a.gts'], ['gbs', 'a.gbs'], ['gtp', 'a.gtp'], ['gbp', 'a.gbp'], ['gko', 'a.gko'], ['gm1', 'a.gm1'], ['g2', 'a.g2'], ['unk', 'board.xyz'], ['none', 'board'], ['dot', '.gbr'], ['trail', 'a.']]) {
  run('ext ' + ext, G('%ADD10C,0.2*%\nD10*\nX0Y0D02*\nX1000Y0D01*'), nm);
}
run('empty name', G('%ADD10C,0.2*%\nD10*\nX0Y0D02*\nX1000Y0D01*'), '');
// not gerber, empty
run('not gerber', 'hello world, nothing here\n');
run('empty file', '');
run('header only', H + 'M02*\n');
run('sniff D01', 'X0Y0D02*\nX100Y100D01*\nM02*');
run('sniff G04', 'G04 hi*\nM02*');
run('sniff MO', '%MOMM*%\nM02*');
// big layer CAPN
{
  let b = '%ADD10C,0.2*%\nD10*\nX0Y0D02*\n';
  for (let i = 0; i < 2600; i++) b += `X${(i * 37) % 9000 + 100}Y${(i * 91) % 9000 + 100}D01*\n`;
  run('big layer tracks', G(b));
  let c = '%ADD10C,0.2*%\nD10*\nX0Y0D02*\n';
  for (let i = 0; i < 1600; i++) c += `X${(i * 37) % 9000 + 100}Y${(i * 91) % 9000 + 100}D01*\n`;
  run('mid layer tracks', G(c));
  let d = '%ADD10R,1X1*%\nD10*\n';
  for (let i = 0; i < 2300; i++) d += `X${(i * 37) % 9000 + 100}Y${(i * 91) % 9000 + 100}D03*\n`;
  run('big layer pads', G(d));
}
// Excellon
const E = (body, head = 'M48\nMETRIC,TZ\nT01C0.8\nT02C1.0\n%\n') => head + body + '\nM30\n';
run('drill holes', E('T01\nX1000Y2000\nX3000Y4000\nT02\nX5.5Y6.5'));
run('drill metric decimal', E('T01\nX10.5Y20.25\nX-3.5Y4', 'M48\nMETRIC\nT01C0.8\n%\n'));
run('drill inch', E('T01\nX1000Y2000', 'M48\nINCH,TZ\nT01C0.032\n%\n'));
run('drill inch LZ', E('T01\nX001000Y002000', 'M48\nINCH,LZ\nT01C0.032\n%\n'));
run('drill metric LZ', E('T01\nX010000Y020000', 'M48\nMETRIC,LZ\nT01C0.8\n%\n'));
run('drill unstated zeros full', E('T01\nX010000Y020000\nX030000Y040000', 'M48\nMETRIC\nT01C0.8\n%\n'));
run('drill unstated zeros short', E('T01\nX1000Y2000\nX3000Y4000', 'M48\nMETRIC\nT01C0.8\n%\n'));
run('drill M71 M72', E('M72\nT01\nX1000Y2000\nM71\nX1000Y2000'));
run('drill slot G85', E('T01\nX1000Y2000G85X3000Y2000'));
run('drill slot G85 y', E('T01\nX1000Y2000G85X3000Y4000'));
run('drill route', E('T01\nG00X1000Y1000\nM15\nG01X5000Y1000\nG01X5000Y3000\nM16\nX9000Y9000'));
run('drill route no tool', E('G00X1000Y1000\nM15\nG01X5000Y1000\nM16'));
run('drill route G00 restart', E('T01\nG00X1000Y1000\nM15\nG01X2000Y1000\nG00X5000Y5000\nG01X6000Y5000\nM16'));
run('drill y only', E('T01\nX1000Y2000\nY3000'));
run('drill x only', E('T01\nX1000Y2000\nX3000'));
run('drill modal tool', E('T01\nX1000Y1000\nT02\nX2000Y2000\nT01\nX3000Y3000'));
run('drill unknown tool', E('T09\nX1000Y2000'));
run('drill tool zero', E('T00\nX1000Y2000'));
run('drill comment', E('; hi\nT01\nX1000Y2000'));
run('drill leading comments', E('T01\nX1000Y2000', ';FILE_FORMAT=4:4\n; more\nM48\nMETRIC,TZ\nT01C0.8\n%\n'));
run('drill M95', E('T01\nX1000Y2000', 'M48\nMETRIC,TZ\nT01C0.8\nM95\n'));
run('drill no body', 'M48\nMETRIC\nT01C0.8\n');
run('drill empty body', E(''));
run('drill G90 G05', E('G90\nG05\nT01\nX1000Y2000'));
run('drill tool in body', E('T03C0.5\nT03\nX1000Y2000'));
run('drill FMAT', 'M48\nFMAT,2\nMETRIC,TZ\nT01C0.8\n%\nT01\nX1000Y2000\nM30\n');
run('drill tool def with feed', E('T01\nX1000Y2000', 'M48\nMETRIC,TZ\nT01F200S65C0.8\n%\n'));
run('drill CRLF', E('T01\nX1000Y2000\nX3000Y4000').replace(/\n/g, '\r\n'));
run('drill M00 end', 'M48\nMETRIC,TZ\nT01C0.8\n%\nT01\nX1000Y2000\nM00\nX3000Y3000\n');
run('drill neg', E('T01\nX-1000Y-2000'));
run('drill plus', E('T01\nX+1000Y+2000'));
run('drill with FS', 'M48\n%FSLAX24Y24*%\nT01C0.8\n%\nT01\nX1000Y2000\n');
{
  let b = 'T01\n';
  for (let i = 0; i < 40; i++) b += `X${i * 1000}Y${i * 500}\n`;
  run('drill many', E(b));
}
// hostile
run('hostile percent', '%FSLAX24Y24*%\n%MOMM*%\n%ADD10C,1*%\n%');
run('hostile no star', '%FSLAX24Y24*%\nD10\nX0Y0D02');
run('hostile garbage blocks', G('%ADD10C,1*%\nD10*\nQQQ*\nX1Y2Z3*\nG99*\nD*\nX0Y0D03*'));
run('hostile huge number', G('%ADD10C,1*%\nD10*\nX99999999999999999999Y1D02*\nX1Y1D01*'));
run('hostile decimal coords', G('%ADD10C,1*%\nD10*\nX1.5Y2.5D02*\nX3.5Y2.5D01*'));
run('hostile FS odd', G('%ADD10C,0.2*%\nD10*\nX1Y1D02*\nX2Y2D01*', '%FSLAX11Y11*%\n%MOMM*%\n'));
run('hostile FS D', G('%ADD10C,0.2*%\nD10*\nX10000Y10000D02*\nX20000Y20000D01*', '%FSDAX24Y24*%\n%MOMM*%\n'));
run('hostile ap NaN', G('%ADD10C,1e999*%\nD10*\nX1Y1D03*'));
run('hostile ap negative', G('%ADD10C,-1*%\nD10*\nX1Y1D03*\nX0Y0D02*\nX1000Y0D01*'));
run('hostile macro huge', mac('VR', '5,1,50000,0,0,3,0', 'VR'));
run('hostile macro outline huge', mac('VR', '4,1,5000,0,0', 'VR'));
run('hostile AM no body', G('%AMEMPTY*%\n%ADD10EMPTY,1*%\nD10*\nX0Y0D03*'));
run('hostile AM redefine', G('%AMA*\n1,1,1,0,0,0*%\n%AMA*\n21,1,2,1,0,0,0*%\n%ADD10A,0*%\nD10*\nX0Y0D03*'));
run('hostile percent in middle', G('%ADD10C,1*%junk%ADD11C,2*%\nD11*\nX0Y0D03*'));
run('hostile unicode', G('G04 caf\u00e9*\n%ADD10C,1*%\nD10*\nX0Y0D03*'));
run('hostile TF without comma', G('%TF.FileFunction*%\n%ADD10C,1*%\nD10*\nX0Y0D03*'));
run('hostile TF many', G('%TF.FileFunction,Copper,L1,Top,Extra*%\n%ADD10C,1*%\nD10*\nX0Y0D03*'));
run('hostile SR bad', G('%ADD10C,1*%\nD10*\n%SRXabc*%\nX0Y0D03*'));
process.stdout.write(JSON.stringify(cases));
