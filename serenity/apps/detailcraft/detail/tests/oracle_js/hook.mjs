// A resolve hook: i18n.js is the echo stub (key#[["name","value"]]), as in every DetailCraft oracle of this folder.
export async function resolve(spec, ctx, next) {
  if (/(^|\/)i18n\.js$/.test(spec)) return { url: new URL('./stub-i18n.mjs', import.meta.url).href, shortCircuit: true };
  return next(spec, ctx);
}
