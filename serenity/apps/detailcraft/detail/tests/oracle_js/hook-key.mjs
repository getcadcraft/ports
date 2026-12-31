// A resolve hook: i18n.js is stub-i18n-key.mjs.
export async function resolve(spec, ctx, next) {
  if (/(^|\/)i18n\.js$/.test(spec)) return { url: new URL('./stub-i18n-key.mjs', import.meta.url).href, shortCircuit: true };
  return next(spec, ctx);
}
