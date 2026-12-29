// Oracle for cvt2d/eps.js with cvt2d/svg.js (0.17.0): readEps(bytes) on EPS programs (arithmetic, stack, control, dictionaries, arrays and
// strings, graphics state and paths, Illustrator operators, text / images / clipping that are counted, binary sections, a DOS EPS header,
// hostile programs). Output: JSON [{ name, src (Latin-1 text), out: { svg, notes, stats, empty } | { error } }].
// usage: JSAPP=<folder holding the 0.17.0 app/> node eps_oracle.mjs > eps_oracle.json   (default folder: cadcraft-0.17.0)
import { pathToFileURL } from 'node:url';
import path from 'node:path';
const app = process.env.JSAPP || 'cadcraft-0.17.0';
const { readEps } = await import(pathToFileURL(path.resolve(app, 'app/cvt2d/eps.js')).href);
const cases = [];
const latin = (s) => Uint8Array.from(s, (c) => c.charCodeAt(0) & 255);
const run = (name, src) => {
  let out;
  try { const r = readEps(latin(src)); out = { svg: r.svg, notes: r.notes, stats: r.stats, empty: r.empty }; } catch (e) { out = { error: e.message }; }
  cases.push({ name, src, out });
};
const P = (body) => '%!PS-Adobe-3.0 EPSF-3.0\n%%BoundingBox: 0 0 200 200\n' + body + '\n';
const T = '/T {0 moveto 1 1 lineto stroke} def ';

// one number computed, then drawn as the x of a line: the value shows in the path
const exprs = [
  '3 4 add', '3 4 sub', '3 4 mul', '3 4 div', '7 2 idiv', '-7 2 idiv', '7 -2 mod', '7.5 2 mod', '-7 2 mod', '2 3 exp', '-8 3 exp', '0.5 -2 exp', '1 0 div', '0 0 div', '-1 sqrt', '16 sqrt',
  '2.5 round', '-2.5 round', '-0.4 round', '2.5 floor', '2.5 ceiling', '-2.5 truncate', '-2.5 abs', '3 neg', '30 sin', '60 cos', '1 1 atan', '-1 -1 atan', '0 -1 atan', '100 ln', '100 log', '0 ln',
  '3 4 max', '3 4 min', '(5) cvi', '(5.7abc) cvi', '5.7 cvi', '-5.7 cvi', '(x) cvr', '(3.5) cvr', '(  -2e2z) cvr', '[1] cvi', 'null cvr',
  '1 2 le {5}{6} ifelse', '2 2 ge {5}{6} ifelse', '(a) (b) lt {1}{2} ifelse', '(b) (a) lt {1}{2} ifelse', '/a (a) eq {1}{2} ifelse', '1 (1) eq {1}{2} ifelse', '1 1.0 eq {1}{2} ifelse', '(abc) (abd) gt {1}{2} ifelse',
  '1 (2) lt {1}{2} ifelse', '(10) 9 gt {1}{2} ifelse', 'true false and {1}{2} ifelse', 'true false or {1}{2} ifelse', 'true true xor {1}{2} ifelse', 'false not {1}{2} ifelse', '5 3 and', '5 3 or', '5 3 xor', '5 not', '-1 not',
  '1 3 bitshift', '16 -2 bitshift', '-16 -2 bitshift', '1 33 bitshift', '1 31 bitshift', '5 3 gt {1}{2} ifelse', '5 5 ne {1}{2} ifelse', 'null null eq {1}{2} ifelse', '[1] [1] eq {1}{2} ifelse', 'true 5 and', 'false 5 and {1}{2} ifelse', '[1] 1 gt {1}{2} ifelse',
  '[1 2 3] length', '(hello) length', '<< /a 1 /b 2 >> length', '5 length', '[1 2 3] 1 get', '(abc) 1 get', '(abc) 5 get', '(abc) -1 get', '[1 2 3] 5 get', '<< /a 7 >> /a get', '<< /a 7 >> /b get', '5 5 get',
  '[10 20 30] 1 2 getinterval aload pop add', '(hello) 1 3 getinterval length', '(hello) -2 5 getinterval length', '[1 2 3 4] 1 2 getinterval length', '1 2 3 3 1 roll sub sub', '1 2 3 3 -1 roll sub sub', '1 2 3 5 1 roll count',
  '1 2 3 1 index add add', '1 2 2 copy add add add', '1 2 3 4 5 5 2 roll pop pop pop pop', 'mark 1 2 3 counttomark', 'mark 1 2 cleartomark 7', '1 2 3 clear count', '1 2 3 count', '1 2 exch sub',
  '3 array length', '-1 array length', '1.5 array length', '3 array dup 1 9 put 1 get', '[1 2 3] aload pop add add', '1 2 3 3 array astore 2 get', '(abc) 99 string length', '300000 string length', '5 string length', '-1 string length',
  '0 1 1 5 {add} for', '5 1 1 0 {pop} for count', '0 2 10 {pop 1} for count', '0 1 0 5 {add} for', '3 -1 1 {} for count', '0 5 {1 add} repeat', '0 {1 add dup 10 gt {exit} if} loop', '0 [1 2 3] {add} forall', '0 (abc) {add} forall',
  '0 << /a 1 /b 2 >> {exch pop add} forall', '{1 0 div} stopped {5}{6} ifelse', '{stop} stopped {1}{2} ifelse', '{7} stopped pop', '{pop pop} stopped {1}{2} ifelse', '/x 5 def x', '/x 5 def /x load', '/x 5 def /x where {pop 1}{2} ifelse',
  '/nope where {pop 1}{2} ifelse', '<< /k 3 >> begin k end', '<< /k 3 >> dup /k known {1}{2} ifelse', '<< /k 3 >> /z known {1}{2} ifelse', '/y 1 def {/y 2 store} exec y', '/q 1 def 5 /q exch store q', '/k 3 def /k undef /k where {pop 1}{2} ifelse',
  'countdictstack', '<< >> begin countdictstack end', '<< >> begin << >> begin cleardictstack countdictstack', 'userdict /a 9 put a', 'systemdict /pop known {1}{2} ifelse', 'currentdict length 0 gt {1}{2} ifelse',
  '{1 2 add} exec', '{3} cvx exec', '[1 2 add] cvx exec', '/add cvx exec', '5 {1 add} dup length', '/x 3 def {x} exec', '{4 5} exec add', 'true {5} if', 'false {5} if 6', '1 {5} if 7', 'true {1}{2} ifelse',
  '/Foo cvn type length', '5 type /integertype eq {1}{2} ifelse', '5.5 type /realtype eq {1}{2} ifelse', '(s) type /stringtype eq {1}{2} ifelse', '[1] type /arraytype eq {1}{2} ifelse', '<<>> type /dicttype eq {1}{2} ifelse', 'true type /booleantype eq {1}{2} ifelse',
  '(abc) cvn length', '12 20 string cvs length', '(abc) 5 string cvs length', 'true 5 string cvs length', '5 save pop restore', 'save pop 1', 'currentfile pop 1', '(x) (y) readstring', 'languagelevel', 'version length', 'vmstatus pop pop', 'usertime', 'rand', '5 srand 3',
  '1 2 3 4 5 6 7 8 9 10 11 12 Lb', '16#FF', '8#17', '2#101', '36#zz', '1#1', '37#1', '0#12', '16#0x1F', '1e2', '1.5e-1', '.5', '-.5', '+5', '5.', '-', '+', '1e', '1.e2',
  '<414243> length', '<4> length', '<41 42  43> length', '<4G> length', '<-5> length', '(a\\nb) length', '(a\\101b) length', '(a\\\nb) length', '(a(b)c) length', '(a\\(b) length', '(\\0) length', '(\\777) length', '(a\\', '<~abc~> length', '<~abc',
  '1 2 [ 3 4 ] length add add', '[ [ 1 2 ] 3 ] length', '<< /a [ 1 2 ] >> /a get length', '<< 1 2 (k) 3 >> length', '<< /a >> length', ']', '>>', 'mark ] length', '1 2 mark 3 4 >> length',
];
for (const e of exprs) run('expr ' + e, P(T + e + ' T'));

const progs = {
  'lines and fills': '0 0 moveto 100 0 lineto 100 100 lineto closepath 1 0 0 setrgbcolor fill 0 1 0 setrgbcolor 10 10 moveto 50 60 lineto stroke',
  'curves': '0 0 moveto 10 20 30 40 50 0 curveto 1 setgray stroke 5 5 moveto 1 1 rlineto 2 2 rmoveto 3 3 rlineto 1 2 3 4 5 6 rcurveto stroke',
  'eofill': '0 0 moveto 100 0 lineto 100 100 lineto 0 100 lineto closepath 25 25 moveto 75 25 lineto 75 75 lineto 25 75 lineto closepath eofill',
  'arcs': '50 50 20 0 90 arc stroke 50 50 20 0 270 arcn stroke 10 10 moveto 50 50 20 30 200 arc stroke 80 80 10 0 360 arc fill 80 80 10 90 90 arc stroke 80 80 10 0 -450 arcn stroke 1 2 3 4 5 arct 1 2 3 4 5 arcto',
  'arc nan': '50 50 20 (a) 90 arc stroke 50 50 1e999 0 90 arc stroke 50 50 20 0 90 arc 0 0 0 NaN 5 arc',
  'rect': '10 10 50 50 rectfill 20 20 5 5 rectstroke 0 0 0 0 rectfill 1 1 -5 -5 rectfill',
  'gsave': '1 0 0 setrgbcolor gsave 0 1 0 setrgbcolor 0 0 moveto 9 9 lineto stroke grestore 0 0 moveto 5 5 lineto stroke grestore grestore 7 7 moveto 8 8 lineto stroke',
  'save restore': 'save 0 1 0 setrgbcolor 2 2 scale restore 0 0 moveto 4 4 lineto stroke 1 0 0 setrgbcolor save pop grestoreall 0 0 moveto 1 1 lineto stroke',
  'matrix': '10 20 translate 2 3 scale 30 rotate 0 0 moveto 10 0 lineto stroke matrix currentmatrix pop [1 0 0 1 5 5] concat 0 0 moveto 1 1 lineto stroke [2 0 0 2 0 0] setmatrix 0 0 moveto 4 4 lineto stroke matrix defaultmatrix pop initmatrix 3 4 transform moveto 3 4 itransform lineto 3 4 dtransform pop pop stroke',
  'matrix bad': '[1 2 3] concat [1 0 0 1 (a) 0] setmatrix 0 0 moveto 9 9 lineto stroke (x) 3 translate 3 (y) scale ( ) rotate',
  'currentpoint': '10 10 moveto currentpoint exch 2 mul exch lineto stroke currentpoint 5 add moveto currentpoint pop 0 lineto stroke 3 4 rmoveto 1 1 rlineto stroke',
  'no current point': 'currentpoint 1 1 rlineto 1 1 rmoveto 1 2 3 4 5 6 rcurveto 1 2 3 4 5 6 curveto stroke',
  'pathbbox': '0 0 moveto 10 20 lineto 30 5 5 5 5 50 curveto pathbbox 0 moveto lineto stroke newpath pathbbox moveto lineto stroke',
  'clippath': 'clippath fill 0 0 moveto 1 1 lineto stroke',
  'colors': '0.2 0.4 0.6 setrgbcolor 0 0 moveto 9 9 lineto stroke 1 0 0 0 setcmykcolor 0 0 moveto 8 8 lineto stroke 0.5 setgray 0 0 moveto 7 7 lineto stroke 2 -1 0.5 setrgbcolor 0 0 moveto 6 6 lineto stroke (x) 5 0 setrgbcolor 0 0 moveto 5 5 lineto stroke 0.1 0.2 0.3 0.4 setcmykcolor 0 0 moveto 4 4 lineto fill 0.3 0.4 0.5 sethsbcolor 0.7 setcolor [/DeviceRGB] setcolorspace',
  'illustrator': '0 0 m 10 0 l 10 10 l h f 0.1 0.2 0.3 0.4 k 5 5 m 20 5 20 20 5 20 c 1 g S 0 0 0 1 K 1 0 0 0 K 3 3 m 10 10 20 20 v 4 4 m 5 5 9 9 y B b s 0 G Xa XA 1 1 1 Xk 2 2 2 2 2 XK u U q Q 3 w 1 j 1 J 4 M [3] 0 d n N W H F *u *U Xu XU Z 1 O 1 R 1 XR 1 Ln LB Ap',
  'illustrator prolog': '/m {moveto} bind def /l {lineto} bind def /c {curveto} bind def /f {fill} def /S {stroke} def 0 0 m 10 10 l S 5 5 m 8 9 3 4 2 2 c f',
  'illustrator c no current': '1 2 3 4 5 6 c 1 2 3 4 v 1 2 3 4 y S',
  'prolog': '/bd {bind def} bind def /d {def} bd /xx 5 d /pt {2 copy moveto 5 add exch 5 add exch lineto} bd 10 20 pt stroke xx xx moveto 20 20 lineto stroke',
  'dict stack': '/D 5 dict def D begin /a 3 def /b a 2 mul def b a moveto 1 1 lineto stroke end a',
  'ifelse nested': '/f {dup 0 gt {dup 5 gt {10}{20} ifelse}{30} ifelse} def 3 f 0 moveto 1 1 lineto stroke 7 f 0 moveto 1 1 lineto stroke -1 f 0 moveto 1 1 lineto stroke',
  'for draw': '0 10 100 { 0 moveto 5 5 lineto } for stroke 10 -2.5 0 { 0 exch moveto 3 3 lineto } for stroke',
  'for edge': '0 0 5 {pop} for 1 0 0 {pop} for 0.1 0.1 1 {0 moveto 1 1 lineto stroke} for (a) 1 3 {pop} for true 1 3 {0 moveto 1 1 lineto stroke} for',
  'repeat draw': '5 {10 10 moveto 20 20 lineto stroke} repeat -1 {1 2 add} repeat (a) {1} repeat',
  'loop exit': '0 {dup 3 gt {pop exit} if dup 0 moveto 4 4 lineto stroke 1 add} loop',
  'exit in repeat in proc': '/g {3 {exit} repeat 7 7 moveto 8 8 lineto stroke} def g 5 5 moveto 6 6 lineto stroke',
  'forall array': '[10 20 30] {dup 0 moveto 1 1 lineto stroke} forall (AB) {0 moveto 2 2 lineto stroke} forall << /k 5 >> {exch pop 0 moveto 3 3 lineto stroke} forall',
  'forall exit': '[1 2 3 4 5] {dup 3 eq {pop exit} if 0 moveto 1 1 lineto stroke} forall (abc) {pop exit} forall 5 5 moveto 9 9 lineto stroke',
  'stopped': '{1 2 add 0 moveto 3 3 lineto stroke stop 4 4 moveto 5 5 lineto stroke} stopped pop 6 6 moveto 7 7 lineto stroke',
  'stop top': '0 0 moveto 9 9 lineto stroke stop 1 1 moveto 2 2 lineto stroke',
  'quit top': '0 0 moveto 9 9 lineto stroke quit 1 1 moveto 2 2 lineto stroke',
  'errors': 'pop pop 1 2 3 foo bar (x) 1 add moveto lineto stroke 5 lineto /x moveto 1 2 curveto fill',
  'unknown names run on': 'nosuch 1 2 moveto 5 6 lineto stroke nosuch2 nosuch3',
  'text': '/Helvetica findfont 12 scalefont setfont 10 10 moveto (hello) show 1 2 (x) ashow 1 2 3 4 (x) widthshow 1 2 3 4 5 6 (x) awidthshow (x) stringwidth pop pop /F 12 selectfont (a) true charpath [1 2] (x) xshow 0 0 moveto 9 9 lineto stroke',
  'text errors': 'show ashow widthshow awidthshow kshow xshow charpath selectfont',
  'clips': '0 0 100 100 rectclip clip eoclip 1 2 3 4 rectclip q Q 0 0 moveto 4 4 lineto stroke',
  'images': 'gsave 10 20 scale 8 8 8 [8 0 0 -8 0 8] {<00FF00FF00FF00FF>} image grestore 0 0 moveto 9 9 lineto stroke colorimage imagemask shfill',
  'image inline data': '/s 8 string def 8 8 8 [8 0 0 -8 0 8] currentfile s readhexstring pop image\n00112233445566778899AABBCCDDEEFF\n00112233445566778899AABBCCDDEEFF\nff00 gg\n0 0 moveto 7 7 lineto stroke',
  'colorimage inline': '8 8 8 [8 0 0 -8 0 8] currentfile false 3 colorimage\n00112233445566778899AABBCCDDEEFF00112233445566778899AABBCCDDEEFF\r\n00112233445566778899AABBCCDDEEFF00112233445566778899AABBCCDDEEFF\r\n0 0 moveto 7 7 lineto stroke',
  'image short data': '8 8 8 [8 0 0 -8 0 8] currentfile image\n0011223344\n0 0 moveto 7 7 lineto stroke',
  'image data tabs': 'imagemask\n \t \t \t \t \t \t \t \t \t\n 1 1 moveto 2 2 lineto stroke',
  'image data long': 'image\n' + 'ABCDEF01'.repeat(60) + '\n5 5 moveto 6 6 lineto stroke',
  'image redefined': '/image {pop 3 3 moveto 4 4 lineto stroke} def 1 image\n00112233445566778899AABBCCDDEEFF\n8 8 moveto 9 9 lineto stroke',
  'BeginBinary': '0 0 moveto 1 1 lineto stroke\n%%BeginBinary: 12\nxxxx 1 2 moveto 3 3 lineto stroke yy\n%%EndBinary\n5 5 moveto 6 6 lineto stroke',
  'BeginData bytes': '%%BeginData: 10 Binary Bytes\n12345 678 9\n 1 1 moveto 2 2 lineto stroke\n%%EndData\n3 3 moveto 4 4 lineto stroke',
  'BeginData lines': '%%BeginData: 4 ASCII Lines\n 1 1 moveto 2 2 lineto stroke\n%%EndData\n3 3 moveto 4 4 lineto stroke',
  'BeginData huge': '%%BeginData: 99999999999\n1 1 moveto 2 2 lineto stroke',
  'BeginData none': '%%BeginData:\n1 1 moveto 2 2 lineto stroke\n%%BeginBinary:   7\r1 2 3 4 5 6 7 8 moveto',
  'eexec': '/x 1 def currentfile eexec \x80\x81\xff garbage 5 5 moveto 6 6 lineto stroke cleartomark 7 7 moveto 8 8 lineto stroke',
  'eexec no end': '1 1 moveto 2 2 lineto stroke eexec 5 5 moveto 6 6 lineto stroke',
  'comments': '% a comment 1 1 moveto\n1 1 moveto 2 2 lineto % trailing\nstroke %%EOF\r3 3 moveto 4 4 lineto stroke',
  'strings': '(abc\\) 1 1 moveto) pop (x\\\\y) length 0 moveto 1 1 lineto stroke (nested (parens) here) length 0 moveto 1 1 lineto stroke',
  'string unterminated': '1 1 moveto 2 2 lineto stroke (abc',
  'hex unterminated': '1 1 moveto 2 2 lineto stroke <414',
  'unbalanced proc': '1 1 moveto 2 2 lineto stroke {1 2 add {3 4 add',
  'extra close': '} } 1 1 moveto 2 2 lineto stroke ) > ] >> ',
  'nested procs': '/a {/b {/c {5 5 moveto 6 6 lineto stroke} def c} def b} def a',
  'literal names': '/foo /bar //baz / 1 1 moveto 2 2 lineto stroke count 3 2 roll',
  'self recursion': '/r {1 add dup 100 lt {r} if} def 0 r 0 moveto 1 1 lineto stroke',
  'proc step limit': '/loopy {1 add dup 1000000 lt {loopy} if} def 5 5 moveto 6 6 lineto stroke 7000000 {1 pop} repeat 8 8 moveto 9 9 lineto stroke',
  'loop cap': '0 {1 add} loop dup 0 moveto 1 1 lineto stroke',
  'many strokes': '1 1 100 {0 moveto 1 1 lineto stroke} for',
  'empty program': '',
  'only whitespace': '   \n\t\n',
  'path nan': '0 0 moveto (a) 5 lineto 1e999 1 lineto -1e999 -1e999 lineto stroke 0 0 0 div moveto 1 1 lineto fill',
  'huge numbers': '1e30 1e30 moveto 1e31 -1e31 lineto stroke 1e-30 1e-30 moveto 5e-5 6e-5 lineto stroke 0.00005 0.00015 moveto 123456.78905 0.5 lineto stroke',
  'rounding': '0.00005 0.00004 moveto 0.12345 0.00015 lineto 2.5 1e21 lineto stroke',
  'colors fill rule': '1 0 0 setrgbcolor 0 0 moveto 10 0 lineto 10 10 lineto fill 0 1 0 setrgbcolor 20 0 moveto 30 0 lineto 30 10 lineto eofill 0 0 1 setrgbcolor 40 0 moveto 50 0 lineto 50 10 lineto stroke',
  'move twice': '0 0 moveto 1 1 moveto 2 2 lineto stroke 3 3 lineto stroke 4 4 moveto closepath closepath fill closepath',
  'closepath no path': 'closepath h stroke fill',
  'closepath current point': '0 0 moveto 10 0 lineto 10 10 lineto closepath 1 1 rlineto stroke',
  'dict ops': '/d1 3 dict def d1 /a 1 put d1 /b 2 put d1 /a get d1 /b get add 0 moveto 1 1 lineto stroke d1 /a undef d1 /a known {1 1 moveto}{2 2 moveto} ifelse 3 3 lineto stroke d1 length 0 moveto 1 1 lineto stroke',
  'dict key kinds': '<< (s) 1 5 2 [1] 3 true 4 >> length 0 moveto 1 1 lineto stroke <</a 1>> dup (a) known {7}{8} ifelse 0 moveto 1 1 lineto stroke',
  'def key kinds': '(s) 5 def s 0 moveto 1 1 lineto stroke 7 8 def 7 0 moveto 1 1 lineto stroke null 3 def',
  'store new': '/zz 4 store zz 0 moveto 1 1 lineto stroke',
  'load missing': '/nothere load 0 moveto 1 1 lineto stroke 5 load',
  'array ops': '[1 2 3] dup 0 7 put 0 get 0 moveto 1 1 lineto stroke [1 2] dup 5 9 put length 0 moveto 1 1 lineto stroke 3 array dup 3 1 put length 0 moveto 1 1 lineto stroke [1 2 3] 1.5 get 0 moveto',
  'array put bad': '[1 2] -1 5 put [1 2] (a) 5 put 5 1 2 put (str) 0 1 put 3 4 astore',
  'aload astore': '[1 2 3] aload pop add add 0 moveto 1 1 lineto stroke 1 2 3 4 4 array astore length 0 moveto 1 1 lineto stroke 5 astore',
  'astore forms': '1 astore (s) astore <<>> astore null astore',
  'getinterval forms': '[1 2 3 4 5] 1 3 getinterval length 0 moveto 1 1 lineto stroke [1 2 3] -1 2 getinterval length 0 moveto 1 1 lineto stroke (hello) 1.5 2 getinterval length 0 moveto 1 1 lineto stroke 5 1 2 getinterval pop',
  'copy forms': '1 2 3 2 copy count 0 moveto 1 1 lineto stroke 1 2 5 copy count 0 moveto 1 1 lineto stroke -1 copy (a) copy',
  'index forms': '1 2 3 0 index 1 index 2 index add add add 0 moveto 1 1 lineto stroke 5 index (a) index -1 index 1.5 index',
  'roll forms': '1 2 3 4 4 2 roll 0 moveto 1 1 lineto stroke 1 2 3 3 5 roll 1 2 3 0 1 roll 1 2 3 3 (a) roll 1 2 3 2.5 1 roll count 0 moveto 1 1 lineto stroke',
  'mark forms': 'mark 1 2 3 cleartomark count 0 moveto 1 1 lineto stroke 1 2 counttomark 0 moveto 1 1 lineto stroke clear [ 1 ] length 0 moveto 1 1 lineto stroke << /a 1 >> /a get 0 moveto 1 1 lineto stroke',
  'cvx forms': '[1 2] cvx 5 cvx /a cvx (a) cvx {1 2} cvx {3} cvlit exec [0 0 moveto 5 5 lineto stroke] cvx exec',
  'bind forms': '/p {1 2 moveto 3 4 lineto stroke} bind def p {} bind pop',
  'type forms': '1 type 1.5 type (a) type /a type [1] type {1} type << >> type true type null type mark type currentfile type save type pop pop pop pop pop pop pop pop pop pop pop pop',
  'cvs cvn forms': '123 20 string cvs (a) 20 string cvs [1 2] 20 string cvs null 20 string cvs /n cvn (a b) cvn 5 cvn {} cvn',
  'string forms': '5 string 0 moveto 1 1 lineto stroke 100000 string length 0 moveto 1 1 lineto stroke (abc) 1 get 0 moveto 1 1 lineto stroke',
  'currentdict forms': 'currentdict systemdict eq {1}{2} ifelse 0 moveto 1 1 lineto stroke userdict currentdict eq {1}{2} ifelse 0 moveto 1 1 lineto stroke globaldict userdict eq {1}{2} ifelse 0 moveto 1 1 lineto stroke statusdict length 0 moveto 1 1 lineto stroke',
  'begin forms': '5 begin end end end countdictstack 0 moveto 1 1 lineto stroke userdict begin /v 4 def end v 0 moveto 1 1 lineto stroke',
  'misc ops': 'product pop version pop languagelevel pop 5 setglobal currentglobal pop flush pstack 5 print 5 = 5 == [1 2] == showpage copypage erasepage 1 2 3 setscreen 1 2 3 4 setcolortransfer {} settransfer 1 setflat 1 setlinewidth 1 setlinecap 1 setlinejoin 1 setmiterlimit [1 2] 0 setdash 1 setoverprint 1 setstrokeadjust <<>> setpagedevice currentpagedevice pop 1 setuserparams 5 flushfile (a) closefile /F findfont 5 scalefont [1 0 0 1 0 0] makefont setfont /N 1 definefont pop /R /C findresource pop /R /I 1 defineresource pop /R /C resourcestatus pop currentcolorspace pop currentlinewidth pop initgraphics initclip flattenpath reversepath strokepath 0 0 moveto 1 1 lineto stroke',
  'misc underflow': 'setglobal closefile print = == srand flushfile setuserparams setcolorspace setlinewidth setlinecap setlinejoin setmiterlimit setflat setoverprint setstrokeadjust settransfer setpagedevice setfont sethsbcolor setdash setscreen setcolortransfer findfont scalefont makefont definefont stringwidth shfill defineresource findresource resourcestatus readstring readhexstring',
  'two-letter underflow': 'w j J M Ln O R XR d k K g G Xa XA Xk XK Lb m l L c C v V y Y',
  'ai quirks': '1 2 m 3 4 l 5 6 L 1 2 3 4 5 6 C 1 2 3 4 V 1 2 3 4 Y 1 2 s 0 0 m 5 5 l s 0 0 m 1 1 l b 0 0 m 1 1 l B f F S n N',
};
for (const [k, v] of Object.entries(progs)) run(k, P(v));
// headers and file kinds
run('plain %!', '%!\n0 0 moveto 5 5 lineto stroke');
run('no header', '0 0 moveto 5 5 lineto stroke');
run('header late', ' '.repeat(1000) + '%!PS\n0 0 moveto 5 5 lineto stroke');
run('header too late', ' '.repeat(1100) + '%!PS\n0 0 moveto 5 5 lineto stroke');
run('preamble before header', 'junk %!PS\n0 0 moveto 5 5 lineto stroke');
run('bbox atend', '%!PS-Adobe-3.0 EPSF-3.0\n%%BoundingBox: (atend)\n clippath fill\n%%BoundingBox: 10 20 110 120\n');
run('bbox bad', '%!PS-Adobe-3.0\n%%BoundingBox: 1.2.3 4 5 6\n clippath fill');
run('bbox negative', '%!PS-Adobe-3.0\n%%BoundingBox:\t-10   -20\r\n30 40\n clippath fill');
run('bbox short', '%!PS-Adobe-3.0\n%%BoundingBox: 1 2 3\n clippath fill');
run('empty', '');
run('string backslash at end', '%!\n(abc\\');
run('binary junk', '\x00\x01\x02\xff\xfe%!PS\x00 0 0 moveto\x00 3 3 lineto stroke');
// DOS EPS
const ps = '%!PS-Adobe-3.0 EPSF-3.0\n%%BoundingBox: 0 0 10 10\n0 0 moveto 9 9 lineto stroke\n';
const dos = (o, l, tail = 'PREVIEW') => '\xc5\xd0\xd3\xc6' + String.fromCharCode(o & 255, (o >> 8) & 255, (o >> 16) & 255, (o >>> 24) & 255, l & 255, (l >> 8) & 255, (l >> 16) & 255, (l >>> 24) & 255) + '\0'.repeat(18) + ps + tail;
run('dos eps', dos(30, ps.length));
run('dos eps long length', dos(30, 5000));
run('dos eps negative offset', dos(-5, 10));
run('dos eps zero length', dos(30, 0));
run('dos eps short', '\xc5\xd0\xd3\xc6\x1e');
run('dos eps nothing after', '\xc5\xd0\xd3\xc6' + '\x1e\0\0\0\x20\0\0\0');
console.log(JSON.stringify(cases));
