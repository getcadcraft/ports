# Port worklist: CadCraft core, JavaScript 0.16.0 against the Rust

What the Rust port is missing from the CadCraft core, module by module. Source of truth for the JavaScript: tag `cadcraft-v0.16.0` of the public CadCraft repository, folder `app/`. The full table (all 666 modules) is in `port-worklist-0.16.csv`.

## Method and limits

- Every module-level function of each JavaScript release was extracted with its size in lines, and looked up by name (camelCase to snake_case) among the functions of the Rust tree. The control module `lencalc.js` (ported with JS oracle tests) matches 88%.
- "Matched" means a Rust function with that name exists. It does not prove the behaviour is the same. "No match" means no such function, not necessarily no feature: the 19 modules listed below were checked by reading the JavaScript and searching the Rust for the behaviour.
- Modules that use the browser (DOM, canvas, WebGL) are marked `ui`; the Rust rewrites those in egui, so their names rarely match.
- Only functions at the top level of a module are counted. Logic inside classes and large command tables is not.

## Result

Across the pure-logic modules, function-line match with the Rust is 54% at 0.10.0 and 45% at 0.16.0. The JavaScript logic grew by about 20,500 lines from 0.10.0 to 0.16.0; matched Rust logic grew by about 6,000.

## Update 2026-12-25

The nine modules marked MISSING below were ported as libraries on 2026-12-25 (FP17.101–123); see `docs/gaps.md` for what each still lacks. The table is the state before that pass.

## Update 2026-12-26

Pull request 4 merged the 0.16.0 gap pass for all eight applications. `arrays.js` is now ported (CAD-014/CAD-015: associative arrays, `arrays-cmd.js`) and `libitem` is ported (CAD-012/CAD-013). The seven other apps each received a 0.16.0 gap pass too (MarkupCraft and TakeoffCraft complete, the rest partway); the union is recorded in the worklists `docs/worklist-0.16/*`. The hand-checked table below is the state before the 2026-12-25 and 2026-12-26 passes.

## Hand-checked modules (the largest unmatched ones)

| Module | Verdict | Evidence |
|---|---|---|
| `classes.js` (262 of 326 lines unmatched, from 0.10.0) | **MISSING** | no object classes (the second way to organise a drawing) |
| `diagram.js` (444 of 545 lines unmatched, from 0.10.0) | **MISSING** | no Mermaid, D2, PlantUML, CSV or draw.io text-to-diagram code |
| `hatch-gradient.js` (299 of 434 lines unmatched, from 0.10.0) | **MISSING** | no gradient fills in the CadCraft hatch code (`cad-geom/src/hatch.rs` has none) |
| `hosted-client.js` (442 of 451 lines unmatched, from 0.16.0) | **MISSING** | no hosted-connector client (`studio/live` is the classroom relay, a different feature) |
| `metafile.js` (567 of 590 lines unmatched, from 0.12.1) | **MISSING** | no EMF/WMF reader or painter anywhere in the Rust tree |
| `ole.js` (399 of 466 lines unmatched, from 0.10.0) | **MISSING** | no compound-file (MS-CFB) reader, no OLE preview, no OLE writer |
| `pdf-vector.js` (291 of 343 lines unmatched, from 0.10.0) | **MISSING** | no PDFATTACH/PDFIMPORT vector extraction for CadCraft (`io-cad/src/pdfimage.rs` is raster) |
| `standards.js` (286 of 508 lines unmatched, from 0.14.0) | **MISSING** | no `.ccstandards` file or drawing standards check |
| `tables-cad.js` (295 of 351 lines unmatched, from 0.10.0) | **MISSING** | no CAD table objects (CADCRAFT_TABLE) in CadCraft |
| `arrays.js` (473 of 542 lines unmatched, from 0.10.0) | **PARTIAL** — completed 2026-12-26 by CAD-014/CAD-015 | plain rectangular and polar arrays exist (`engine/src/cmd/arrange.rs`, `array_cmd`, `array_copies`). The editable (associative) array, its CADCRAFT_ARRAY data, grips, explode and replace-item are absent |
| `dyn-eval.js` (320 of 419 lines unmatched, from 0.12.1) | **PARTIAL** | `io-cad/src/dyn_blocks.rs` (815 lines) reads and writes DWG dynamic blocks with their visibility states. Nothing evaluates parameters and actions (stretch, flip, lookup, array) |
| `agents.js` (646 of 794 lines unmatched, from 0.10.0) | **re-architected, not checked in depth** | MCP/agent wiring lives in `studio/mcp`; `installAgents` (546 lines) has no same-named function |
| `blockforms.js` (397 of 433 lines unmatched, from 0.14.0) | **not applicable** | batching/painting of block references for Canvas Path2D; the Rust app has its own renderer |
| `commands3d.js` (397 of 427 lines unmatched, from 0.10.0) | **present, renamed** | `engine/src/cmd/solid3d.rs` (1,134 lines), `bool3d.rs`, UI `cad3dtab.rs`: EXTRUDE, PRESSPULL, BOX, CYLINDER, WEDGE, 3DORBIT, VSCURRENT |
| `geom.js` (580 of 2181 lines unmatched, from 0.10.0) | **mostly present** | 73% of function lines match by name; the unmatched 48 functions are small helpers (distBlock, lineLeft, blockBox, richRuns, ...). Not checked one by one |
| `host.js` (619 of 841 lines unmatched, from 0.10.0) | **not applicable** | the browser host shell (recent files, sessions, folder handles); the Rust app is native |
| `layertools.js` (402 of 497 lines unmatched, from 0.10.0) | **present, renamed** | `engine/src/cmd/layers.rs`, `cad/src/layertools.rs`, `laytrans.rs`, `laywalk.rs`: LAYISO, LAYMRG, LAYWALK |
| `pcommands.js` (467 of 499 lines unmatched, from 0.10.0) | **present, renamed** | `engine/src/cmd/param.rs` (1,216 lines): GEOMCONSTRAINT / DIMCONSTRAINT commands |
| `walk.js` (308 of 452 lines unmatched, from 0.10.0) | **present, renamed** | `cad-geom/src/walk.rs` (859 lines) |

Of the 19, 9 are missing outright, 2 are partial, 4 were false alarms because the Rust uses other names, and 4 are mostly present, re-architected or not applicable.

## Next largest logic modules, not yet hand-checked

| Module | From | Lines | Unmatched lines | Rust files that matched |
|---|---|---|---|---|
| `anno-scale-cad.js` | 0.10.0 | 274 | 254 | small plot bimres |
| `tables.js` | 0.10.0 | 402 | 245 | mleaderstyle asm_pack nest_stock |
| `acis-cad.js` | 0.10.0 | 302 | 243 | ocr cadset util |
| `draft-small.js` | 0.10.0 | 241 | 241 | - |
| `textrecover.js` | 0.15.0 | 493 | 213 | gsolve thin_region shading_images |
| `pdfimport-curves.js` | 0.16.0 | 236 | 201 | vec arcs arcs_lib |
| `packver.js` | 0.10.0 | 201 | 190 | usd_codec exr_cube dxf_model |
| `floors.js` | 0.10.0 | 216 | 188 | reference model slabs |
| `bomzones-cad.js` | 0.10.0 | 254 | 187 | xdata w_objects compare |
| `drawing-content.js` | 0.14.0 | 237 | 182 | laytrans js readers |
| `dyn-values.js` | 0.12.1 | 237 | 180 | geomclean gis_analysis nurbs |
| `walls-tools.js` | 0.10.0 | 211 | 180 | script table_read commands |
| `region2d.js` | 0.10.0 | 233 | 175 | script gsolve my_objects |
| `walls-joins.js` | 0.10.0 | 183 | 175 | wapi mep_route_systems wind_seismic_asce7 |
| `blockparams.js` | 0.10.0 | 818 | 173 | blockparams bits asm_links |
| `dimkinds.js` | 0.10.0 | 204 | 173 | dimbreak vec geom |
| `mline-edit.js` | 0.15.0 | 345 | 166 | dwg3d mep_layout nurbs_vec |
| `tables-cmd.js` | 0.10.0 | 179 | 166 | mleaderstyle report props |
| `autocomplete.js` | 0.10.0 | 286 | 163 | gis_poly plate_mesh emboss |
| `crs-pick-shared.js` | 0.10.0 | 249 | 162 | jv crs civilmass |
| `cadui-cmdline.js` | 0.11.0 | 159 | 159 | - |
| `stdlib.js` | 0.10.0 | 182 | 159 | crs_pick inputprof plantsteel |
| `stb.js` | 0.12.1 | 339 | 157 | plotstyle plot dwg_import |
| `cadui-textedit.js` | 0.11.0 | 151 | 151 | - |
| `mtext.js` | 0.10.0 | 206 | 151 | formula expr doc_query |
| `paramblock-item.js` | 0.12.1 | 395 | 150 | blockparams nest_stock laser |
| `pdfimport-fills.js` | 0.16.0 | 200 | 148 | plot clipjob mep_ufh_geom |
| `swsketch.js` | 0.10.0 | 197 | 145 | swsketch sketch jv |
| `groups.js` | 0.10.0 | 198 | 143 | asm_groups model holenote |
| `geodwg.js` | 0.10.0 | 390 | 141 | featureline mesh_curve jsx |
| `acis-plan.js` | 0.12.1 | 138 | 138 | - |
| `plotstyle.js` | 0.10.0 | 290 | 136 | plotstyle model_links bidsend |
| `thumbnail.js` | 0.12.1 | 135 | 133 | appicon pt_output dir |
| `toolpalettes.js` | 0.14.0 | 198 | 130 | model arch_symbol_sets skp |
| `legacy-text.js` | 0.10.0 | 181 | 128 | folder vff ifc_journal |
| `clipboard.js` | 0.10.0 | 342 | 127 | clip tables_formula step |
| `connectors.js` | 0.14.0 | 193 | 126 | refgeom mesh_curve sketch |
| `spline-cmd.js` | 0.10.0 | 141 | 126 | mep_write intersection mep_layout |
| `shx.js` | 0.10.0 | 268 | 125 | exr_write mod edit |
| `plan2d-open.js` | 0.12.1 | 124 | 123 | usd_codec |

## Refresh 2026-12-26 (after pull request 4)

The same method re-run on the merged main (`docs/port-worklist-0.16.csv` is now this run's table; 666 modules, 467 logic). These rows are from name matching only, not hand-checked.

- Across the pure-logic modules, function-line match is 59% at 0.10.0 and **52% at 0.16.0** (it was 54% and 45% before pull request 4 and the nine FP17 modules; the 0.10.0 figure rose too because Rust functions elsewhere now match older names).
- Unmatched logic lines at 0.16.0: 21,989 (was 25,493).
- 103 logic modules still have no matching Rust function at all (first list below).

### Logic modules with no matching Rust function

- `draft-small.js` (241 lines, from 0.10.0)
- `dyn-values.js` (237 lines, from 0.12.1)
- `conic.js` (175 lines, from 0.12.1)
- `cadui-cmdline.js` (159 lines, from 0.11.0)
- `register.js` (158 lines, from 0.10.0)
- `smartblocks-cmd.js` (157 lines, from 0.10.0)
- `cadui-textedit.js` (151 lines, from 0.11.0)
- `session-file.js` (149 lines, from 0.14.0)
- `acis-plan.js` (138 lines, from 0.12.1)
- `pdf-geo-read.js` (134 lines, from 0.15.0)
- `highlight.js` (125 lines, from 0.15.0)
- `overkill-cmd.js` (111 lines, from 0.10.0)
- `hatch-real.js` (103 lines, from 0.12.1)
- `picture-adjust.js` (103 lines, from 0.13.0)
- `tween-cmd.js` (93 lines, from 0.12.1)
- `dyngrips.js` (84 lines, from 0.10.0)
- `pdf-textfont.js` (83 lines, from 0.12.1)
- `draft-small-cmd.js` (82 lines, from 0.10.0)
- `viewport-adjust.js` (81 lines, from 0.14.0)
- `plot-pictures.js` (76 lines, from 0.14.0)
- `plot-windows.js` (73 lines, from 0.14.0)
- `blockthumb.js` (71 lines, from 0.10.0)
- `dynin.js` (71 lines, from 0.10.0)
- `gds.js` (67 lines, from 0.10.0)
- `cmdnames.js` (65 lines, from 0.15.0)
- `pdf-systemfonts.js` (64 lines, from 0.12.1)
- `cadui-panes.js` (62 lines, from 0.11.0)
- `cadui-toolbar.js` (60 lines, from 0.11.0)
- `xref-watch.js` (59 lines, from 0.14.0)
- `textrecover-refs.js` (58 lines, from 0.15.0)
- `asbuilt.js` (58 lines, from 0.10.0)
- `rulers-cmd.js` (54 lines, from 0.15.0)
- `mline-cmd.js` (52 lines, from 0.10.0)
- `plan2d-aids-cmd.js` (49 lines, from 0.12.1)
- `fx-cad.js` (48 lines, from 0.15.0)
- `conic-cmd.js` (48 lines, from 0.12.1)
- `blend-file.js` (47 lines, from 0.15.0)
- `propsui-sections.js` (46 lines, from 0.11.0)
- `classes-cmd.js` (45 lines, from 0.10.0)
- `sortents.js` (44 lines, from 0.12.1)
- `addons-file.js` (42 lines, from 0.10.0)
- `curves.js` (42 lines, from 0.15.0)
- `pdf-emit.js` (40 lines, from 0.10.0)
- `mleader-edit-cmd.js` (39 lines, from 0.10.0)
- `plot-tiles.js` (39 lines, from 0.13.0)
- `laser-file.js` (38 lines, from 0.10.0)
- `clip-geom.js` (37 lines, from 0.15.0)
- `fx-cmd.js` (37 lines, from 0.15.0)
- `draworder.js` (33 lines, from 0.10.0)
- `hatch-extras-cmd.js` (31 lines, from 0.10.0)
- `review-file.js` (29 lines, from 0.14.0)
- `new-drawing-policy.js` (27 lines, from 0.10.0)
- `xlink-file.js` (27 lines, from 0.14.0)
- `dimtext-grip.js` (26 lines, from 0.12.1)
- `objectscale-cmd.js` (26 lines, from 0.10.0)
- `cleanup-tools-cmd.js` (25 lines, from 0.10.0)
- `addon-needed.js` (24 lines, from 0.14.0)
- `fills-store.js` (24 lines, from 0.16.0)
- `vault-compare.js` (24 lines, from 0.10.0)
- `revcloud-scale.js` (23 lines, from 0.14.0)
- `bconstruct.js` (21 lines, from 0.12.1)
- `guides-file.js` (21 lines, from 0.15.0)
- `cadui-settings.js` (20 lines, from 0.11.0)
- `selectpoly-cmd.js` (20 lines, from 0.12.1)
- `publish-set.js` (18 lines, from 0.10.0)
- `drawaids-cmd.js` (17 lines, from 0.12.1)
- `wblock.js` (17 lines, from 0.10.0)
- `seltotals.js` (16 lines, from 0.10.0)
- `compare-file.js` (15 lines, from 0.14.0)
- `inside-rest.js` (15 lines, from 0.13.0)
- `sheetset-ps.js` (15 lines, from 0.14.2)
- `lockedlayers.js` (14 lines, from 0.10.0)
- `tracking.js` (14 lines, from 0.10.0)
- `vault-block.js` (13 lines, from 0.10.0)
- `cbor.js` (12 lines, from 0.11.0)
- `plotreport.js` (11 lines, from 0.12.1)
- `bundle-cad.js` (10 lines, from 0.10.0)
- `credits-cmd.js` (10 lines, from 0.10.0)
- `lwdisplay.js` (10 lines, from 0.10.0)
- `audit-cmd.js` (10 lines, from 0.10.0)
- `addon-job-worker.js` (8 lines, from 0.12.1)
- `selwords-cmd.js` (8 lines, from 0.12.1)
- `legacy-text-cmd.js` (8 lines, from 0.10.0)
- `plotshow.js` (6 lines, from 0.15.0)
- `clipexport.js` (5 lines, from 0.12.1)
- `textpath-cmd.js` (5 lines, from 0.12.1)
- `touch-crosshair.js` (4 lines, from 0.10.0)
- `vault-cmd.js` (4 lines, from 0.10.0)
- `mleader-file.js` (4 lines, from 0.10.0)
- `sheetviews-io.js` (2 lines, from 0.14.2)
- `access-cmd.js` (2 lines, from 0.10.0)
- `isodraft-cmd.js` (2 lines, from 0.10.0)
- `toolpalettes-cmd.js` (2 lines, from 0.14.0)
- `cheatsheet.js` (1 lines, from 0.10.0)
- `lispedit-cmd.js` (1 lines, from 0.10.0)
- `makeviewport-cmd.js` (1 lines, from 0.12.1)
- `objhide-cmd.js` (1 lines, from 0.10.0)
- `sheetviews-panel.js` (1 lines, from 0.14.2)
- `ucs-face-cmd.js` (1 lines, from 0.14.0)
- `ui-util.js` (1 lines, from 0.10.0)
- `undo-report.js` (1 lines, from 0.10.0)
- `usd-cadcraft.js` (1 lines, from 0.10.0)
- `leader-cmd.js` (1 lines, from 0.16.0)

### The 40 largest gaps (logic modules, by unmatched lines)

| Module | From | Function lines | Matched | Unmatched lines | Before |
|---|---|---|---|---|---|
| `geom.js` | 0.10.0 | 2181 | 73% | 580 | 580 |
| `pcommands.js` | 0.10.0 | 499 | 6% | 467 | 467 |
| `layertools.js` | 0.10.0 | 497 | 19% | 402 | 402 |
| `commands3d.js` | 0.10.0 | 427 | 1% | 397 | 397 |
| `blockforms.js` | 0.14.0 | 433 | 8% | 396 | 397 |
| `dyn-eval.js` | 0.12.1 | 419 | 17% | 320 | 320 |
| `walk.js` | 0.10.0 | 452 | 32% | 308 | 308 |
| `anno-scale-cad.js` | 0.10.0 | 274 | 7% | 254 | 254 |
| `acis-cad.js` | 0.10.0 | 302 | 14% | 243 | 243 |
| `draft-small.js` | 0.10.0 | 241 | 0% | 241 | 241 |
| `tables.js` | 0.10.0 | 402 | 28% | 241 | 245 |
| `tables-cad.js` | 0.10.0 | 351 | 37% | 222 | 295 |
| `textrecover.js` | 0.15.0 | 493 | 48% | 189 | 213 |
| `bomzones-cad.js` | 0.10.0 | 254 | 26% | 187 | 187 |
| `pdfimport-curves.js` | 0.16.0 | 236 | 16% | 183 | 201 |
| `drawing-content.js` | 0.14.0 | 237 | 10% | 182 | 182 |
| `dyn-values.js` | 0.12.1 | 237 | 0% | 180 | 180 |
| `floors.js` | 0.10.0 | 216 | 12% | 180 | 188 |
| `walls-tools.js` | 0.10.0 | 211 | 12% | 180 | 180 |
| `region2d.js` | 0.10.0 | 233 | 22% | 175 | 175 |
| `walls-joins.js` | 0.10.0 | 183 | 4% | 175 | 175 |
| `blockparams.js` | 0.10.0 | 818 | 78% | 173 | 173 |
| `dimkinds.js` | 0.10.0 | 204 | 14% | 173 | 173 |
| `mline-edit.js` | 0.15.0 | 345 | 15% | 166 | 166 |
| `tables-cmd.js` | 0.10.0 | 179 | 5% | 166 | 166 |
| `autocomplete.js` | 0.10.0 | 286 | 20% | 163 | 163 |
| `cadui-cmdline.js` | 0.11.0 | 159 | 0% | 159 | 159 |
| `stdlib.js` | 0.10.0 | 182 | 9% | 159 | 159 |
| `metafile.js` | 0.12.1 | 590 | 72% | 157 | 567 |
| `cadui-textedit.js` | 0.11.0 | 151 | 0% | 151 | 151 |
| `crs-pick-shared.js` | 0.10.0 | 249 | 23% | 151 | 162 |
| `paramblock-item.js` | 0.12.1 | 395 | 32% | 150 | 150 |
| `pdfimport-fills.js` | 0.16.0 | 200 | 2% | 148 | 148 |
| `swsketch.js` | 0.10.0 | 197 | 25% | 145 | 145 |
| `groups.js` | 0.10.0 | 198 | 27% | 143 | 143 |
| `mtext.js` | 0.10.0 | 206 | 19% | 143 | 151 |
| `acis-plan.js` | 0.12.1 | 138 | 0% | 138 | 138 |
| `stb.js` | 0.12.1 | 339 | 47% | 138 | 157 |
| `plotstyle.js` | 0.10.0 | 290 | 48% | 136 | 136 |
| `thumbnail.js` | 0.12.1 | 135 | 1% | 133 | 133 |

See also `port-worklist-all-apps-0.16.md`: the same method over all eight applications (this file covers only the CadCraft application, and only the top level of its `app/` folder).
