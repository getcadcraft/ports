Node scripts that produced the tests/data/*_oracle.json files of this slice (v4) from the 0.17.0 JavaScript.
Run: APP=<0.17.0 app folder> node --import ./loader.mjs <name>_oracle.mjs > ../data/<file>.json (the scripts print their own run line at the top)
loader.mjs/hooks.mjs map the bare imports `delaunator` and `robust-predicates` to vendored copies in an nm/ folder next to them (not included here; the two packages are the ones in the workspace vendor folder).
