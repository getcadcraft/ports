// Oracle for cs-lex.js (0.17.0): the CraftScript lexer, tokens and CsError (message, line, col, file).
//   node tests/cs_lex_oracle.mjs <app dir> tests/data/cs_lex_oracle.json
import { setup } from './fp19b/common.mjs';
const S = await setup(process.argv);
const { run, imp } = S;
const L = await imp('cs-lex.js');
const srcs = [
  '', '   ', '\n', 'x = 1', 'x = 1;\ny = 2\n', 'a = [1 2 3]', 'a = [1 -2]', 'a = [1 - 2]', 'a = [1 -2 + 3]', "a = [a' b']", "a = [a 'b']", "a = x'", "a = x.'", "b = 'it''s'", 'b = "say ""hi"""', "b = 'open", 'b = "open', "b = 'a\nb'",
  'c = {1, "a"; 2, "b"}', 'c = {1 "a"\n2 "b"}', 'm = [1 2\n3 4]', 'm = [1 2;\n3 4;\n]', 'm = [\n1 2\n3 4\n]', 'f(1, 2)', 'f (1, 2)', '[f (1) g(2)]', '[a (1)]', '[a, (1)]', '[1 @f]', '[~a ~b]', '[a ~b]', '[a ~= b]', '[a == b]', '[a != b]', 'x != y', '!x', 'x = !y',
  '% comment\nx = 1 % tail', '%{\nblock\n%}\nx = 1', '%{\nouter\n%{\ninner\n%}\n%}\nx=2', '%{\nnever closed', '  %{\n  x\n  %}\n', 'x = 1 %{ not a block', '%{ text\n%}', '%{\n%}',
  'x = 1 + ...\n 2', 'x = [1 ...\n 2]', 'x = 1...', 'x = 1... comment\n+ 2', 'y = 1....', 'y = 1.*2', 'y = 1./2', 'y = 1.^2', "y = 1.'", 'y = 1.\\2', 'y = 1.5', 'y = .5', 'y = 5.', 'y = 1e5', 'y = 1E-5', 'y = 1e+5', 'y = 1e', 'y = 1ex', 'y = 12abc', 'y = 3i', 'y = 3j', 'y = 3if', 'y = 0x10', 'y = 1e999', 'y = 1.e3', 'y = 1.2.3', 'y = 1..2',
  'if x\n  y\nend', 'for i = 1:10\n  disp(i)\nend', 'while true\nbreak\nend', 'function f()\nreturn\nend', 'x = a(end)', 'x = [a(end) 1]', 'x = [end 1]', 'x = [1 end]', 'switch a\ncase 1\notherwise\nend', 'try\ncatch\nend', 'global g\npersistent p', 'parfor k=1:3\nend',
  'a.b.c = 1', 'a.(n) = 2', 'x = a.*b./c.\\d.^e', 'x = a^b\\c', 'x = a&&b||c', 'x=a<=b>=c', 'x = (1)', 'x = (1', 'x = 1)', 'x = [1', 'x = [1)', 'x = (1]', 'x = {1', 'x = {1]', ']', '}', ')', 'x = [(1 2)]', 'x = [(1, 2) 3]', 'x = [1 (2 3)]', '((((', '[[[',
  'x = [1 2;]', 'x = [1 2 ;]', 'x = [1 2,]', 'x = [1\n]', 'x = [\n]', 'x = {\n}', 'x = [1 2\n\n3 4]', 'x = (1 +\n2)', 'x = (1\n)', 'x = [1,\n2]',
  'x = @(a) a + 1', 'f = @sin', 'x = 1 # hash', 'x = $', 'x = `', 'x = 1 ? 2', 'é = 1', 'x = "é✓"', "x = 'é✓'", 'x = 1\r\ny = 2\r\n', 'x = 1\ty = 2', 'x\f=\v1', 'x = [1\t2]', 'x = [1\r\n2]',
  'a = [ 1 , 2 ]', 'a = [1 , 2]', 'a = [ -1 ]', 'a = [ 1 -1 ]', 'a = [1 - 1]', 'a = [1 -1]', 'a = [1 +1]', 'a = [x -y]', 'a = [x - y]', 'a = [x -\ty]', 'a=[x\t-y]', 'a = [1 -', 'a = [1 +]',
  "a = [x' y']", "a = [x '", "a = [x' ']", "a = {x', y'}", "x'", "''", "'' ''", '"" ""', 'x(1)(2)', 'x{1}{2}', 'x = [1 2](1)',
  'disp("a")\ndisp(\'b\')\n', 'x = 1;;;', ';;', ',', '\n\n\nx\n\n\n', 'a.b', 'a . b', 'x = 5 : 2 : 20', 'x(:, 1)', 'x = ~y', 'x = ~~y', 'a ~= b', 'a ~=b', 'x\n%{\n%}',
  'x = "a\\nb"', "x = 'a\\nb'", '"\u2028"', '\u00a0x', 'x\u00a0= 1', '\ufeffx = 1',
];
for (const s of srcs) run('lex', { src: s }, () => { try { return { toks: L.lex(s) }; } catch (e) { return { err: e.message, line: e.line, col: e.col, file: e.file ?? null }; } });
for (const f of ['m.cs', '']) for (const s of ['x = (1', 'x = 1)', "x = 'a", '%{\n', 'x = $']) run('lex', { src: s, file: f }, () => { try { return { toks: L.lex(s, f) }; } catch (e) { return { err: e.message, line: e.line, col: e.col, file: e.file ?? null }; } });
// a long source: counts only
const big = Array.from({ length: 300 }, (_, k) => `v${k} = [${k} ${k + 1} -${k}]; % c\n`).join('');
run('lexCount', { n: 300 }, () => { const t = L.lex(big); return { n: t.length, last: t[t.length - 1], mid: t[1000], autos: t.filter((x) => x.auto).length }; });
S.save();
