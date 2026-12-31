Generators of the site-writer and site-input oracle data (0.17.0 JavaScript), reproducing the committed files byte for byte:
  is_oracle.mjs  -> ../data/ifc_civil_site_oracle.json   (APP=<0.17.0 app folder> node is_oracle.mjs > ../data/ifc_civil_site_oracle.json; no loader needed)
  si_oracle.mjs  -> ../data/site_input_oracle.json       (needs the loader of ../oracle_js_w4_v4 and its nm/ folder of the vendored delaunator and robust-predicates)
  ../oracle_js_w4_v3/s3_oracle.mjs -> ../data/site3d_scene17_oracle.json (already committed, verified to reproduce the file exactly)
Check: run the command and `cmp` the output with the data file.
