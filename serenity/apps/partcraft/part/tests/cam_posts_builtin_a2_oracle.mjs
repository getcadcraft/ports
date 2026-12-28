// Oracle for cam-posts-builtin.js (PartCraft 0.17.0), run unchanged under node.
//   node tests/cam_posts_builtin_a2_oracle.mjs /path/to/apps-src/partcraft-0.17.0/app tests/data/cam_posts_builtin_a2_oracle.json
import { start } from './cam_a2_lib.mjs';
const { run, copy, finish } = await start(import.meta, process.argv);
const P = await copy('cam-posts-builtin.js', 'canned');
run('builtin', {}, () => P.BUILTIN_POSTS);
for (const w of [false, true]) for (const l of [false, true]) run('canned', { w, l }, () => P.canned(w, l));
for (const kind of [...Object.keys(P.BUILTIN_POSTS), 'nope', '']) for (const [id, name] of [['mine', 'My post'], ['a-b_c', 'x\r\ny\nz'], ['$&', '$$'], ['$`', "$'"], ['', ''], ['id$1', 'n$0']]) run('postCopy', { kind, id, name }, () => P.postCopy(kind, id, name));
for (const [id, name] of [['mine', 'My post'], ['a', 'two\nlines\r\nhere'], ['', ''], ['$&', '$1']]) run('blankPost', { id, name }, () => P.blankPost(id, name));
run('samplePostProgram', {}, () => P.samplePostProgram());
finish();
