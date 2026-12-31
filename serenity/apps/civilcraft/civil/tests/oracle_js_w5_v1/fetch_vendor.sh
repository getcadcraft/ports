#!/bin/sh
# Creates ./nm/delaunator and ./nm/robust-predicates (the folders the loaders hooks.mjs map the bare imports to), from the
# npm registry. Needs network and npm; run once in this folder. The oracle data in ../data was made with exactly these versions.
set -e
here=$(cd "$(dirname "$0")" && pwd)
tmp=$(mktemp -d)
cd "$tmp"
npm pack delaunator@5.1.0 robust-predicates@3.0.3 >/dev/null
for p in delaunator-5.1.0 robust-predicates-3.0.3; do
  name=${p%-*}
  mkdir -p "$here/nm/$name"
  tar -xzf "$p.tgz"
  rm -rf "$here/nm/$name"
  mv package "$here/nm/$name"
done
rm -rf "$tmp"
echo "nm/ ready in $here"
