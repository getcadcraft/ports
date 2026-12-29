export const t = (k, v) => v === undefined ? k : k + '#' + JSON.stringify(Object.entries(v).map(([a, b]) => [a, String(b)]));
export const has = () => true;
export const locale = () => 'en';
export default { t };
export const fill = (s) => s; export const plural = () => 'other'; export const missing = () => [];
