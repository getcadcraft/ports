# Generators of the wave-5 oracle data (0.17.0 JavaScript)

See `README.txt` for which script makes which data file. `si_oracle.mjs` (and the generators in `../oracle_js_w4_v4`) import the bare
packages `delaunator` and `robust-predicates`; their `loader.mjs`/`hooks.mjs` map those to an `nm/` folder next to the loader. That folder
is not committed.

## Getting the two packages

| package | version | licence |
|---|---|---|
| `delaunator` | 5.1.0 | ISC |
| `robust-predicates` | 3.0.3 | Unlicense |

These are the unchanged npm packages, the versions the 0.17.0 release pins (`app/release.json`, `app/manifest.json`).

    sh fetch_vendor.sh        # needs npm and network; npm packs both versions into ./nm/delaunator and ./nm/robust-predicates

then copy or link `nm/` next to the loader of the generator you run (for example `../oracle_js_w4_v4/nm`) and run

    APP=<0.17.0 app folder> node --import ./loader.mjs si_oracle.mjs > ../data/site_input_oracle.json

Offline alternative: the website's vendored copies of the same releases (`assets/vendor/delaunator/5.1.0/`,
`assets/vendor/robust-predicates/3.0.3/`) are the same files.
