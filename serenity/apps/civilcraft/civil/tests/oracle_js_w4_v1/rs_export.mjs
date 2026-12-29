const APP = process.env.APP || './app';
const { STANDARDS } = await import(APP + '/roadstd/roadstd.js');
console.log(JSON.stringify(STANDARDS));
