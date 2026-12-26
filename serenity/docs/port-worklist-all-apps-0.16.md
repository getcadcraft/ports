# Port worklist: all eight applications, JavaScript 0.16.0 against the Rust

What the Rust port is missing, module by module, for every application. Source of truth: each application's `app/` folder at its 0.16.0 release (CadCraft, BimCraft, CivilCraft, DetailCraft, MarkupCraft, ModelCraft, PartCraft, TakeoffCraft). The full table is `port-worklist-all-apps-0.16.csv` (one row per unique module, 4,763 modules; `apps` says which applications ship it).

## Method and limits

- Every function of each module (subfolders included) was extracted with its size in lines and looked up by name (camelCase to snake_case) among the Rust functions. A name found in the Rust of the application that ships the module, or elsewhere in the workspace when the name is specific (7+ characters or with an underscore), counts as matched; short names found only elsewhere are `weak`; no Rust function of that name is `none`.
- A module that is byte-identical in several applications is listed once and labelled `shared`.
- Name matching shows that a function exists, not that it behaves the same. `none` means no Rust function of that name, not necessarily no feature. These rows are NOT hand-checked.
- Modules that use the browser (DOM, canvas, WebGL) are marked `ui` and left out of the totals below: the Rust rewrites those in egui, so names rarely match.
- Only top-level functions are counted; logic inside classes and big command tables is not.

## Result by application (logic modules only)

| Application | Logic modules | Function lines | Matched | Unmatched lines | Modules with no Rust match at all |
|---|---|---|---|---|---|
| partcraft | 728 | 125,523 | 39% | 69,465 | 120 |
| bimcraft | 739 | 88,782 | 44% | 46,316 | 113 |
| shared | 739 | 99,531 | 60% | 38,191 | 96 |
| cadcraft | 462 | 58,637 | 54% | 25,431 | 78 |
| modelcraft | 208 | 29,717 | 62% | 10,382 | 39 |
| civilcraft | 269 | 29,322 | 63% | 10,316 | 32 |
| detailcraft | 66 | 10,703 | 92% | 782 | 4 |
| markupcraft | 58 | 6,374 | 87% | 625 | 2 |
| takeoffcraft | 49 | 7,498 | 83% | 613 | 3 |
| **all** | 3318 | 456,087 | 52% | 202,121 | 487 |

Not comparable with the earlier CadCraft-only list (`port-worklist-0.16.md`): that one read only the top-level files of CadCraft's `app/` folder and left out its subfolders.

## partcraft: the 25 largest gaps

| Module | Applications | Function lines | Matched | Unmatched lines |
|---|---|---|---|---|
| `sheet-mesh.js` | partcraft | 3451 | 52% | 1666 |
| `hardware.js` | partcraft | 1322 | 8% | 1209 |
| `cam-paths.js` | partcraft | 1202 | 8% | 1101 |
| `assembly.js` | partcraft | 1468 | 34% | 973 |
| `gear-math.js` | partcraft | 951 | 11% | 837 |
| `frame/frame-panel.js` | partcraft | 895 | 8% | 823 |
| `swmacro.js` | partcraft | 4340 | 33% | 777 |
| `bodies.js` | partcraft | 1462 | 45% | 765 |
| `form.js` | partcraft | 1124 | 30% | 725 |
| `brep-bodies.js` | partcraft | 686 | 0% | 686 |
| `cs-lib-linalg.js` | partcraft | 716 | 7% | 655 |
| `hardware-mesh.js` | partcraft | 615 | 0% | 615 |
| `drawing-dims.js` | partcraft | 785 | 18% | 613 |
| `brep-design.js` | partcraft | 584 | 3% | 568 |
| `sldprt/shape.js` | partcraft | 658 | 15% | 551 |
| `boxlid.js` | partcraft | 552 | 0% | 549 |
| `drawing-model.js` | partcraft | 599 | 14% | 517 |
| `tetmesh.js` | partcraft | 544 | 6% | 511 |
| `brep.js` | partcraft | 685 | 26% | 503 |
| `weldment.js` | partcraft | 556 | 16% | 468 |
| `kernel.js` | partcraft | 1034 | 56% | 454 |
| `select-rules.js` | partcraft | 461 | 7% | 429 |
| `boxlid-mesh.js` | partcraft | 426 | 3% | 408 |
| `surface.js` | partcraft | 783 | 51% | 384 |
| `drawing-anchors.js` | partcraft | 629 | 21% | 384 |

## bimcraft: the 25 largest gaps

| Module | Applications | Function lines | Matched | Unmatched lines |
|---|---|---|---|---|
| `wall-adopt.js` | bimcraft | 551 | 16% | 458 |
| `plan-annos.js` | bimcraft | 758 | 41% | 446 |
| `views-model.js` | bimcraft | 509 | 15% | 431 |
| `cost5d.js` | bimcraft | 532 | 14% | 417 |
| `analytical-ifc.js` | bimcraft | 418 | 3% | 404 |
| `wall-shape.js` | bimcraft | 444 | 11% | 391 |
| `res-stair.js` | bimcraft | 470 | 23% | 361 |
| `ifc-edit.js` | bimcraft | 356 | 0% | 356 |
| `wall-stack-model.js` | bimcraft | 631 | 44% | 355 |
| `render-bim.js` | bimcraft | 361 | 3% | 351 |
| `addons/bimcraft-api-more.js` | bimcraft | 485 | 0% | 319 |
| `planting-model.js` | bimcraft | 333 | 9% | 302 |
| `wall-tools.js` | bimcraft | 290 | 3% | 282 |
| `elec-circuits.js` | bimcraft | 385 | 26% | 279 |
| `cutters-model.js` | bimcraft | 399 | 30% | 273 |
| `model-walls.js` | bimcraft | 662 | 60% | 268 |
| `elev-edit.js` | bimcraft | 333 | 20% | 267 |
| `load-takedown.js` | bimcraft | 313 | 15% | 266 |
| `sweeps-model.js` | bimcraft | 339 | 19% | 265 |
| `design-checks.js` | bimcraft | 299 | 12% | 262 |
| `props-sheet.js` | bimcraft | 460 | 45% | 253 |
| `dwg-compile3d.js` | bimcraft | 340 | 27% | 248 |
| `model-workplane.js` | bimcraft | 291 | 12% | 248 |
| `view-copies.js` | bimcraft | 289 | 12% | 246 |
| `model-curtain.js` | bimcraft | 286 | 17% | 236 |

## shared: the 25 largest gaps

| Module | Applications | Function lines | Matched | Unmatched lines |
|---|---|---|---|---|
| `render/anim.js` | bimcraft+modelcraft+partcraft+partcraft | 1240 | 21% | 971 |
| `frame/frame-panel.js` | cadcraft+bimcraft+detailcraft | 895 | 4% | 862 |
| `nurbs/analytic.js` | modelcraft+partcraft | 983 | 24% | 704 |
| `acis/tess.js` | cadcraft+modelcraft+partcraft | 781 | 13% | 672 |
| `nurbs/brep.js` | modelcraft+partcraft | 837 | 25% | 625 |
| `nurbs/reverse.js` | modelcraft+partcraft | 782 | 20% | 613 |
| `io/meshfmt/fzstd.js` | bimcraft+modelcraft | 582 | 3% | 561 |
| `ifc/fixups.js` | bimcraft+civilcraft+detailcraft+modelcraft+takeoffcraft | 615 | 14% | 531 |
| `nurbs/step.js` | modelcraft+partcraft | 473 | 11% | 422 |
| `dwg/nongraphic-write.js` | cadcraft+bimcraft+civilcraft+detailcraft+modelcraft+partcraft | 486 | 22% | 381 |
| `io/meshfmt/read-blend.js` | bimcraft+modelcraft | 371 | 0% | 371 |
| `plants/plants.js` | bimcraft+civilcraft+modelcraft | 401 | 10% | 356 |
| `exr/exr.js` | bimcraft+modelcraft+partcraft | 578 | 39% | 354 |
| `io/3dm/objects.js` | modelcraft+partcraft | 562 | 29% | 348 |
| `nurbs/tools.js` | modelcraft+partcraft | 380 | 7% | 347 |
| `frame/frame-concrete-panel.js` | cadcraft+bimcraft+detailcraft | 679 | 50% | 337 |
| `frame/frame-dynamics-panel.js` | cadcraft+bimcraft+detailcraft+partcraft | 385 | 15% | 326 |
| `rvt-reader.js` | bimcraft+takeoffcraft | 331 | 13% | 289 |
| `io/sc/eval.js` | modelcraft+partcraft | 371 | 24% | 274 |
| `laser/laser-plan.js` | cadcraft+partcraft | 272 | 0% | 271 |
| `frame/rc-prestress.js` | cadcraft+bimcraft+detailcraft | 272 | 1% | 268 |
| `frame/frame-loads-panel.js` | cadcraft+bimcraft+detailcraft+partcraft | 270 | 1% | 267 |
| `nurbs/solid.js` | modelcraft+partcraft | 542 | 51% | 263 |
| `laser/laser-testgrid.js` | cadcraft+partcraft | 338 | 23% | 260 |
| `kernel-smlib/convert.js` | modelcraft+partcraft | 322 | 21% | 255 |

## cadcraft: the 25 largest gaps

| Module | Applications | Function lines | Matched | Unmatched lines |
|---|---|---|---|---|
| `geom.js` | cadcraft | 2181 | 73% | 580 |
| `pcommands.js` | cadcraft | 499 | 6% | 467 |
| `layertools.js` | cadcraft | 497 | 19% | 402 |
| `commands3d.js` | cadcraft | 427 | 7% | 397 |
| `blockforms.js` | cadcraft | 433 | 9% | 396 |
| `plan2d/walls.js` | cadcraft | 519 | 31% | 326 |
| `dyn-eval.js` | cadcraft | 419 | 21% | 320 |
| `walk.js` | cadcraft | 452 | 32% | 308 |
| `lisp/builtins.js` | cadcraft | 404 | 29% | 286 |
| `anno-scale-cad.js` | cadcraft | 274 | 7% | 254 |
| `m3d/io.js` | cadcraft | 1277 | 80% | 245 |
| `lisp/curve.js` | cadcraft | 444 | 32% | 244 |
| `acis-cad.js` | cadcraft | 302 | 20% | 243 |
| `draft-small.js` | cadcraft | 241 | 0% | 241 |
| `tables-cad.js` | cadcraft | 351 | 37% | 222 |
| `cvt2d/eps.js` | cadcraft | 294 | 23% | 211 |
| `process/capeopen/package.js` | cadcraft | 412 | 49% | 210 |
| `lisp/cadfns.js` | cadcraft | 268 | 22% | 209 |
| `cvt2d/gerber.js` | cadcraft | 221 | 9% | 200 |
| `textrecover.js` | cadcraft | 493 | 51% | 189 |
| `bomzones-cad.js` | cadcraft | 254 | 26% | 187 |
| `pdfimport-curves.js` | cadcraft | 236 | 22% | 183 |
| `drawing-content.js` | cadcraft | 237 | 16% | 182 |
| `floors.js` | cadcraft | 216 | 13% | 180 |
| `dyn-values.js` | cadcraft | 237 | 19% | 180 |

## modelcraft: the 25 largest gaps

| Module | Applications | Function lines | Matched | Unmatched lines |
|---|---|---|---|---|
| `io/gltf-read.js` | modelcraft | 546 | 8% | 486 |
| `mesh/quad-remesh.js` | modelcraft | 658 | 26% | 469 |
| `grow/fur.js` | modelcraft | 371 | 18% | 263 |
| `io/pbr.js` | modelcraft | 389 | 33% | 260 |
| `io.js` | modelcraft | 1277 | 80% | 245 |
| `io/ply.js` | modelcraft | 544 | 60% | 217 |
| `grow/branching.js` | modelcraft | 231 | 12% | 200 |
| `io/gltf-import.js` | modelcraft | 581 | 68% | 186 |
| `io/obj.js` | modelcraft | 282 | 35% | 177 |
| `sheet-notes.js` | modelcraft | 270 | 25% | 175 |
| `render-mc.js` | modelcraft | 174 | 7% | 162 |
| `mesh/quad-field.js` | modelcraft | 278 | 39% | 162 |
| `shapes-shelf-brick.js` | modelcraft | 212 | 27% | 155 |
| `anim/constraints.js` | modelcraft | 168 | 1% | 149 |
| `anim/retarget.js` | modelcraft | 155 | 6% | 146 |
| `io/fbx-import.js` | modelcraft | 439 | 65% | 143 |
| `print-hollow.js` | modelcraft | 157 | 10% | 142 |
| `anim/deform.js` | modelcraft | 140 | 0% | 140 |
| `shapes-shelf-nametag.js` | modelcraft | 185 | 25% | 138 |
| `anim/physics.js` | modelcraft | 163 | 15% | 135 |
| `ws-curve.js` | modelcraft | 238 | 36% | 132 |
| `part-link-mc.js` | modelcraft | 127 | 0% | 127 |
| `solids.js` | modelcraft | 203 | 37% | 127 |
| `anim/rig.js` | modelcraft | 174 | 27% | 127 |
| `shapes-shelf.js` | modelcraft | 302 | 51% | 126 |

## civilcraft: the 25 largest gaps

| Module | Applications | Function lines | Matched | Unmatched lines |
|---|---|---|---|---|
| `landscape/irrigation.js` | civilcraft | 373 | 7% | 346 |
| `eg-agent.js` | civilcraft | 328 | 2% | 323 |
| `powerline/don.js` | civilcraft | 385 | 29% | 275 |
| `landscape/hardscape.js` | civilcraft | 352 | 24% | 246 |
| `civil-agent.js` | civilcraft | 258 | 7% | 240 |
| `drawing-arcs.js` | civilcraft | 294 | 18% | 222 |
| `featureline-pi.js` | civilcraft | 232 | 12% | 203 |
| `landscape/planting.js` | civilcraft | 416 | 55% | 179 |
| `element-styles.js` | civilcraft | 358 | 47% | 176 |
| `landscape/sheets.js` | civilcraft | 175 | 2% | 172 |
| `powerline/sag.js` | civilcraft | 206 | 6% | 169 |
| `parcel-styles.js` | civilcraft | 250 | 32% | 157 |
| `cutfill-3d.js` | civilcraft | 157 | 0% | 157 |
| `featureline.js` | civilcraft | 465 | 66% | 156 |
| `sitelink-civil.js` | civilcraft | 170 | 8% | 154 |
| `site3d-objects.js` | civilcraft | 152 | 0% | 152 |
| `powerline/pl-agent.js` | civilcraft | 291 | 51% | 144 |
| `landscape/ls-agent.js` | civilcraft | 287 | 51% | 142 |
| `drawing.js` | civilcraft | 186 | 25% | 139 |
| `collector.js` | civilcraft | 165 | 16% | 138 |
| `pipes.js` | civilcraft | 233 | 44% | 131 |
| `featureline-edit.js` | civilcraft | 191 | 31% | 131 |
| `ifc-native.js` | civilcraft | 186 | 20% | 125 |
| `geo-run.js` | civilcraft | 136 | 9% | 123 |
| `geo-agent.js` | civilcraft | 252 | 51% | 123 |

## detailcraft: the 25 largest gaps

| Module | Applications | Function lines | Matched | Unmatched lines |
|---|---|---|---|---|
| `rc/sheets.js` | detailcraft | 342 | 33% | 219 |
| `drawings.js` | detailcraft | 1176 | 87% | 148 |
| `marks.js` | detailcraft | 135 | 48% | 63 |
| `mitre-preview.js` | detailcraft | 61 | 0% | 52 |
| `analysis-view.js` | detailcraft | 50 | 18% | 41 |
| `kept-marks.js` | detailcraft | 55 | 42% | 32 |
| `clash.js` | detailcraft | 155 | 80% | 31 |
| `connections.js` | detailcraft | 1064 | 97% | 29 |
| `nest.js` | detailcraft | 49 | 53% | 23 |
| `rc/laps.js` | detailcraft | 157 | 86% | 22 |
| `prep-draw.js` | detailcraft | 25 | 0% | 20 |
| `interfaces-detailcraft.js` | detailcraft | 19 | 0% | 19 |
| `rc/elements.js` | detailcraft | 689 | 97% | 18 |
| `nc1.js` | detailcraft | 198 | 93% | 14 |
| `joint-check.js` | detailcraft | 185 | 93% | 13 |
| `constructability.js` | detailcraft | 30 | 67% | 10 |
| `profiles.js` | detailcraft | 110 | 92% | 9 |
| `analysis.js` | detailcraft | 706 | 99% | 7 |
| `pdf.js` | detailcraft | 131 | 95% | 6 |
| `ui-util.js` | detailcraft | 1 | 0% | 1 |
| `shop.js` | detailcraft | 112 | 99% | 1 |
| `autopilot.js` | detailcraft | 72 | 99% | 1 |
| `rc-detail.js` | detailcraft | 157 | 99% | 1 |
| `dwgout.js` | detailcraft | 65 | 98% | 1 |
| `usd-detailcraft.js` | detailcraft | 58 | 98% | 1 |

## markupcraft: the 25 largest gaps

| Module | Applications | Function lines | Matched | Unmatched lines |
|---|---|---|---|---|
| `pdf-write.js` | markupcraft | 229 | 55% | 104 |
| `rotate.js` | markupcraft | 97 | 0% | 88 |
| `hatch.js` | markupcraft | 105 | 33% | 70 |
| `base-edit.js` | markupcraft | 555 | 79% | 62 |
| `pdf-read.js` | markupcraft | 305 | 81% | 58 |
| `forms.js` | markupcraft | 194 | 73% | 53 |
| `bcf.js` | markupcraft | 113 | 71% | 33 |
| `shapes.js` | markupcraft | 186 | 83% | 31 |
| `imagestamp.js` | markupcraft | 66 | 53% | 31 |
| `private-notes.js` | markupcraft | 58 | 50% | 24 |
| `tasks.js` | markupcraft | 229 | 90% | 18 |
| `legend.js` | markupcraft | 18 | 11% | 16 |
| `units.js` | markupcraft | 51 | 41% | 13 |
| `review-link.js` | markupcraft | 48 | 71% | 9 |
| `handles-layer.js` | markupcraft | 7 | 0% | 7 |
| `csv.js` | markupcraft | 45 | 73% | 4 |
| `model.js` | markupcraft | 302 | 93% | 3 |
| `textsearch.js` | markupcraft | 38 | 97% | 1 |
| `pages.js` | markupcraft | 156 | 100% | 0 |
| `batchlink.js` | markupcraft | 55 | 76% | 0 |
| `holes.js` | markupcraft | 58 | 100% | 0 |
| `redline.js` | markupcraft | 48 | 100% | 0 |
| `titleblock.js` | markupcraft | 79 | 100% | 0 |
| `font.js` | markupcraft | 57 | 100% | 0 |
| `summary.js` | markupcraft | 10 | 90% | 0 |

## takeoffcraft: the 25 largest gaps

| Module | Applications | Function lines | Matched | Unmatched lines |
|---|---|---|---|---|
| `export.js` | takeoffcraft | 517 | 60% | 207 |
| `agents.js` | takeoffcraft | 301 | 32% | 202 |
| `countmarker.js` | takeoffcraft | 101 | 0% | 101 |
| `model.js` | takeoffcraft | 1893 | 63% | 60 |
| `level.js` | takeoffcraft | 208 | 91% | 18 |
| `estimate-layout.js` | takeoffcraft | 42 | 64% | 15 |
| `handles-item-to.js` | takeoffcraft | 7 | 0% | 7 |
| `clipboard.js` | takeoffcraft | 148 | 97% | 1 |
| `usd-takeoffcraft.js` | takeoffcraft | 1 | 0% | 1 |
| `snap.js` | takeoffcraft | 24 | 96% | 1 |
| `cadgeom.js` | takeoffcraft | 151 | 100% | 0 |
| `scene3d.js` | takeoffcraft | 103 | 100% | 0 |
| `supply.js` | takeoffcraft | 177 | 100% | 0 |
| `scaletext.js` | takeoffcraft | 38 | 100% | 0 |
| `learn.js` | takeoffcraft | 311 | 99% | 0 |
| `bid.js` | takeoffcraft | 156 | 100% | 0 |
| `fixedqty.js` | takeoffcraft | 100 | 100% | 0 |
| `library.js` | takeoffcraft | 212 | 100% | 0 |
| `legend.js` | takeoffcraft | 188 | 100% | 0 |
| `pdfset.js` | takeoffcraft | 29 | 100% | 0 |
| `xlsx.js` | takeoffcraft | 1 | 100% | 0 |
| `match.js` | takeoffcraft | 121 | 100% | 0 |
| `pickpath.js` | takeoffcraft | 146 | 100% | 0 |
| `tagqty.js` | takeoffcraft | 36 | 100% | 0 |
| `cadmarks.js` | takeoffcraft | 1 | 100% | 0 |
