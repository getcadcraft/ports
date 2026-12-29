// Resolves the bare imports of the app's modules (delaunator, robust-predicates) from ./nm (the vendored copies).
import { register } from 'node:module';
register('./hooks.mjs', import.meta.url);
