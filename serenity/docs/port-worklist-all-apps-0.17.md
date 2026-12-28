# Port worklist: all eight applications, JavaScript 0.17.0 against the Rust

What the Rust port is missing, module by module, for every application, measured against each application's 0.17.0 release (`app/` folder of tag `<app>-v0.17.0`). One row per unique module in `port-worklist-all-apps-0.17.csv` (5,776 modules; `apps` says which applications ship it). The function-level lists are in `missing-functions/`.

## Method and limits

- Every function of each module (subfolders included) was extracted with its size in lines and looked up by name (camelCase to snake_case) among the Rust functions. A name found in the Rust of the application that ships the module, or elsewhere in the workspace when the name is specific (7+ characters or with an underscore), counts as matched; short names found only elsewhere are `weak`; no Rust function of that name is `none`.
- A module byte-identical in several applications is listed once and labelled `shared`.
- Name matching shows that a function exists, not that it behaves the same. `none` means no Rust function of that name, not necessarily no feature (a function can exist as a method or under another name). Not hand-checked.
- Browser modules (DOM, canvas, WebGL) are `ui` and left out of the totals. Only top-level functions are counted.

## Result by application (logic modules only), 2026-12-28, after port waves 1 and 2

| Application | Logic modules | Function lines | Matched | Unmatched lines | Modules with no Rust match at all |
|---|---|---|---|---|---|
| partcraft | 1059 | 175,547 | 38% | 98,451 | 219 |
| bimcraft | 939 | 114,585 | 42% | 61,989 | 167 |
| shared | 831 | 117,853 | 59% | 45,153 | 99 |
| cadcraft | 491 | 64,410 | 52% | 29,425 | 87 |
| civilcraft | 290 | 32,295 | 59% | 12,377 | 33 |
| modelcraft | 236 | 33,946 | 83% | 5,553 | 24 |
| detailcraft | 101 | 17,391 | 70% | 4,862 | 9 |
| takeoffcraft | 49 | 7,508 | 85% | 475 | 1 |
| markupcraft | 58 | 6,369 | 93% | 321 | 0 |
| **all** | 4054 | 569,904 | 51% | 258,606 | 639 |

## partcraft: the 25 largest gaps

| Module | Applications | Function lines | Matched | Unmatched lines |
|---|---|---|---|---|
| `sheet-mesh.js` | partcraft | 4231 | 51% | 2056 |
| `form.js` | partcraft | 2060 | 25% | 1472 |
| `assembly.js` | partcraft | 1652 | 33% | 1111 |
| `tool-sweep.js` | partcraft | 1484 | 12% | 1110 |
| `cam-paths.js` | partcraft | 1469 | 33% | 986 |
| `bodies.js` | partcraft | 1874 | 49% | 929 |
| `kernel.js` | partcraft | 1536 | 45% | 837 |
| `frame/frame-panel.js` | partcraft | 895 | 8% | 823 |
| `swmacro.js` | partcraft | 4340 | 33% | 777 |
| `brep-design.js` | partcraft | 775 | 2% | 759 |
| `sketch3d.js` | partcraft | 1233 | 33% | 752 |
| `brep-bodies.js` | partcraft | 718 | 0% | 718 |
| `hardware-mesh.js` | partcraft | 701 | 0% | 701 |
| `drawing-dims.js` | partcraft | 876 | 18% | 683 |
| `cs-lib-linalg.js` | partcraft | 716 | 7% | 655 |
| `brep.js` | partcraft | 855 | 25% | 641 |
| `sheet-loft.js` | partcraft | 690 | 11% | 614 |
| `plate-read.js` | partcraft | 917 | 33% | 604 |
| `boxlid.js` | partcraft | 575 | 0% | 571 |
| `weldment.js` | partcraft | 678 | 16% | 571 |
| `sldprt/shape.js` | partcraft | 658 | 19% | 525 |
| `tetmesh.js` | partcraft | 544 | 6% | 511 |
| `weld-joints.js` | partcraft | 745 | 29% | 499 |
| `drawing-model.js` | partcraft | 568 | 15% | 480 |
| `gear-hypoid.js` | partcraft | 558 | 12% | 478 |

## bimcraft: the 25 largest gaps

| Module | Applications | Function lines | Matched | Unmatched lines |
|---|---|---|---|---|
| `cutters-model.js` | bimcraft | 685 | 23% | 516 |
| `views-model.js` | bimcraft | 592 | 13% | 513 |
| `plan-annos.js` | bimcraft | 834 | 42% | 485 |
| `mep-model.js` | bimcraft | 1685 | 72% | 458 |
| `res-stair.js` | bimcraft | 586 | 23% | 448 |
| `cost5d.js` | bimcraft | 543 | 14% | 427 |
| `render-bim.js` | bimcraft | 412 | 2% | 402 |
| `wall-shape.js` | bimcraft | 449 | 12% | 396 |
| `res-terrain.js` | bimcraft | 785 | 51% | 380 |
| `wall-host.js` | bimcraft | 483 | 22% | 378 |
| `wall-stack-model.js` | bimcraft | 631 | 44% | 355 |
| `work-status.js` | bimcraft | 375 | 7% | 348 |
| `joins-model.js` | bimcraft | 426 | 19% | 342 |
| `explode-trade.js` | bimcraft | 435 | 26% | 324 |
| `design-checks.js` | bimcraft | 359 | 10% | 322 |
| `addons/bimcraft-api-more.js` | bimcraft | 485 | 0% | 319 |
| `planting-model.js` | bimcraft | 333 | 9% | 302 |
| `family-sketch.js` | bimcraft | 493 | 30% | 289 |
| `mass-cage.js` | bimcraft | 384 | 22% | 289 |
| `model-footings.js` | bimcraft | 323 | 12% | 283 |
| `sim-agents.js` | bimcraft | 292 | 3% | 283 |
| `wall-tools.js` | bimcraft | 294 | 4% | 282 |
| `elec-circuits.js` | bimcraft | 389 | 26% | 281 |
| `family-edit.js` | bimcraft | 848 | 67% | 271 |
| `model-walls.js` | bimcraft | 666 | 60% | 269 |

## shared: the 25 largest gaps

| Module | Applications | Function lines | Matched | Unmatched lines |
|---|---|---|---|---|
| `frame/frame-panel.js` | cadcraft+bimcraft+detailcraft | 966 | 3% | 933 |
| `render/anim.js` | bimcraft+civilcraft+modelcraft+partcraft+partcraft | 1240 | 27% | 906 |
| `nurbs/brep.js` | modelcraft+partcraft | 907 | 27% | 658 |
| `nurbs/reverse.js` | modelcraft+partcraft | 845 | 21% | 657 |
| `ifc/fixups.js` | cadcraft+bimcraft+civilcraft+detailcraft+modelcraft+takeoffcraft | 695 | 12% | 611 |
| `nurbs/tools.js` | modelcraft+partcraft | 692 | 8% | 589 |
| `io/meshfmt/fzstd.js` | bimcraft+modelcraft | 582 | 3% | 561 |
| `kernel-smlib/profile-solid.js` | modelcraft+partcraft | 589 | 15% | 501 |
| `kernel-smlib/blend.js` | modelcraft+partcraft | 683 | 26% | 461 |
| `plants/plants.js` | cadcraft+bimcraft+civilcraft+modelcraft | 474 | 9% | 429 |
| `kernel-smlib/offset.js` | modelcraft+partcraft | 451 | 5% | 428 |
| `dwg/nongraphic-write.js` | cadcraft+bimcraft+civilcraft+detailcraft+modelcraft+partcraft | 486 | 22% | 381 |
| `io/meshfmt/read-blend.js` | bimcraft+modelcraft | 371 | 0% | 371 |
| `nurbs/solid.js` | modelcraft+partcraft | 648 | 44% | 362 |
| `exr/exr.js` | bimcraft+civilcraft+modelcraft+partcraft | 578 | 39% | 354 |
| `frame/frame-concrete-panel.js` | cadcraft+bimcraft+detailcraft | 673 | 50% | 334 |
| `frame/frame-dynamics-panel.js` | cadcraft+bimcraft+detailcraft+partcraft | 385 | 15% | 326 |
| `m3d/shapes-shelf-resize.js` | cadcraft+modelcraft | 341 | 6% | 322 |
| `nurbs/blend.js` | modelcraft+partcraft | 427 | 28% | 305 |
| `raster/trace.js` | cadcraft+bimcraft+civilcraft+modelcraft+partcraft | 467 | 36% | 301 |
| `tables.js` | cadcraft+partcraft | 455 | 29% | 291 |
| `rvt-reader.js` | bimcraft+takeoffcraft | 331 | 13% | 289 |
| `nurbs/mutual.js` | modelcraft+partcraft | 493 | 40% | 285 |
| `io/sc/eval.js` | modelcraft+partcraft | 371 | 26% | 274 |
| `frame/frame-loads-panel.js` | cadcraft+bimcraft+detailcraft | 275 | 1% | 272 |

## cadcraft: the 25 largest gaps

| Module | Applications | Function lines | Matched | Unmatched lines |
|---|---|---|---|---|
| `geom.js` | cadcraft | 2223 | 74% | 574 |
| `solid-imprint.js` | cadcraft | 636 | 17% | 496 |
| `pcommands.js` | cadcraft | 499 | 6% | 467 |
| `commands3d.js` | cadcraft | 451 | 7% | 421 |
| `layertools.js` | cadcraft | 510 | 19% | 415 |
| `docx-place.js` | cadcraft | 1023 | 40% | 405 |
| `blockforms.js` | cadcraft | 486 | 17% | 403 |
| `fcf.js` | cadcraft | 488 | 22% | 382 |
| `plan2d/walls.js` | cadcraft | 524 | 32% | 326 |
| `dyn-eval.js` | cadcraft | 419 | 21% | 320 |
| `boundarycut.js` | cadcraft | 492 | 33% | 309 |
| `walk.js` | cadcraft | 453 | 32% | 308 |
| `boundarycut-cmd.js` | cadcraft | 330 | 8% | 300 |
| `dims-solid.js` | cadcraft | 433 | 28% | 295 |
| `m3d/section-layers.js` | cadcraft | 595 | 41% | 290 |
| `lisp/builtins.js` | cadcraft | 404 | 29% | 286 |
| `drawing-content.js` | cadcraft | 355 | 15% | 284 |
| `anno-scale-cad.js` | cadcraft | 274 | 7% | 254 |
| `acis-cad.js` | cadcraft | 304 | 19% | 245 |
| `lisp/curve.js` | cadcraft | 444 | 32% | 244 |
| `draft-small.js` | cadcraft | 241 | 0% | 241 |
| `vstyle-cmd.js` | cadcraft | 303 | 25% | 226 |
| `tables-cad.js` | cadcraft | 351 | 37% | 222 |
| `process/capeopen/package.js` | cadcraft | 412 | 49% | 210 |
| `lisp/cadfns.js` | cadcraft | 268 | 22% | 209 |

## civilcraft: the 25 largest gaps

| Module | Applications | Function lines | Matched | Unmatched lines |
|---|---|---|---|---|
| `landscape/irrigation.js` | civilcraft | 373 | 7% | 346 |
| `siteplan-set.js` | civilcraft | 554 | 32% | 324 |
| `eg-agent.js` | civilcraft | 328 | 2% | 323 |
| `powerline/don.js` | civilcraft | 385 | 29% | 275 |
| `intersection-corridor.js` | civilcraft | 328 | 19% | 265 |
| `landscape/hardscape.js` | civilcraft | 352 | 24% | 246 |
| `element-styles.js` | civilcraft | 488 | 47% | 244 |
| `civil-agent.js` | civilcraft | 258 | 7% | 240 |
| `drawing-arcs.js` | civilcraft | 294 | 18% | 222 |
| `featureline-pi.js` | civilcraft | 232 | 12% | 203 |
| `landscape/planting.js` | civilcraft | 417 | 54% | 180 |
| `landscape/sheets.js` | civilcraft | 175 | 2% | 172 |
| `featureline.js` | civilcraft | 482 | 65% | 171 |
| `powerline/sag.js` | civilcraft | 206 | 6% | 169 |
| `point-create.js` | civilcraft | 255 | 34% | 168 |
| `pipes.js` | civilcraft | 267 | 38% | 165 |
| `parcel-styles.js` | civilcraft | 250 | 32% | 157 |
| `cutfill-3d.js` | civilcraft | 157 | 0% | 157 |
| `feature-templates.js` | civilcraft | 179 | 13% | 155 |
| `sitelink-civil.js` | civilcraft | 170 | 8% | 154 |
| `site3d-objects.js` | civilcraft | 152 | 0% | 152 |
| `featureline-edit.js` | civilcraft | 204 | 29% | 144 |
| `powerline/pl-agent.js` | civilcraft | 291 | 51% | 144 |
| `landscape/ls-agent.js` | civilcraft | 287 | 51% | 142 |
| `collector.js` | civilcraft | 165 | 16% | 138 |

## modelcraft: the 25 largest gaps

| Module | Applications | Function lines | Matched | Unmatched lines |
|---|---|---|---|---|
| `section-layers.js` | modelcraft | 595 | 51% | 290 |
| `detail-swap.js` | modelcraft | 262 | 19% | 211 |
| `skp/legacy.js` | modelcraft | 1153 | 81% | 204 |
| `tool-tray-solid.js` | modelcraft | 272 | 38% | 169 |
| `picture-frame-two.js` | modelcraft | 216 | 19% | 168 |
| `render-mc.js` | modelcraft | 220 | 24% | 167 |
| `trace-frames.js` | modelcraft | 206 | 24% | 156 |
| `mold-solid.js` | modelcraft | 379 | 61% | 146 |
| `anim/deform.js` | modelcraft | 140 | 4% | 135 |
| `shapes-shelf-nametag.js` | modelcraft | 229 | 42% | 132 |
| `part-link-mc.js` | modelcraft | 127 | 0% | 127 |
| `ws-curve.js` | modelcraft | 238 | 38% | 127 |
| `soft/formula.js` | modelcraft | 144 | 12% | 127 |
| `mesh/plane-cut.js` | modelcraft | 255 | 51% | 126 |
| `grow/grow-mc.js` | modelcraft | 147 | 14% | 124 |
| `picture-frame-solid.js` | modelcraft | 360 | 66% | 122 |
| `mesh/modifiers.js` | modelcraft | 303 | 60% | 118 |
| `sheet-draw.js` | modelcraft | 322 | 61% | 117 |
| `finishes-mc.js` | modelcraft | 133 | 27% | 97 |
| `io/3dm-import.js` | modelcraft | 139 | 33% | 93 |
| `round-corner.js` | modelcraft | 439 | 80% | 86 |
| `skp-import.js` | modelcraft | 751 | 89% | 81 |
| `io.js` | modelcraft | 1345 | 93% | 81 |
| `mesh/decimate-guard.js` | modelcraft | 147 | 47% | 78 |
| `group-bool.js` | modelcraft | 145 | 48% | 75 |

## detailcraft: the 25 largest gaps

| Module | Applications | Function lines | Matched | Unmatched lines |
|---|---|---|---|---|
| `connections.js` | detailcraft | 1529 | 69% | 471 |
| `rc/sheets.js` | detailcraft | 560 | 20% | 434 |
| `shop.js` | detailcraft | 416 | 27% | 303 |
| `drawings.js` | detailcraft | 1466 | 80% | 293 |
| `rc/handbars.js` | detailcraft | 599 | 50% | 290 |
| `recognize.js` | detailcraft | 221 | 10% | 196 |
| `rc/barlaps.js` | detailcraft | 366 | 41% | 186 |
| `clash-fix.js` | detailcraft | 282 | 35% | 166 |
| `dim-adjust.js` | detailcraft | 302 | 46% | 157 |
| `rc/placed.js` | detailcraft | 215 | 29% | 153 |
| `marks.js` | detailcraft | 222 | 33% | 142 |
| `nc1.js` | detailcraft | 450 | 69% | 130 |
| `bolt-limits.js` | detailcraft | 160 | 21% | 127 |
| `dapped.js` | detailcraft | 155 | 14% | 123 |
| `cope.js` | detailcraft | 118 | 3% | 115 |
| `rc/barends.js` | detailcraft | 142 | 25% | 104 |
| `clash.js` | detailcraft | 216 | 62% | 82 |
| `dimrows.js` | detailcraft | 121 | 36% | 76 |
| `rc/barops.js` | detailcraft | 168 | 37% | 74 |
| `slot.js` | detailcraft | 80 | 11% | 71 |
| `purlin.js` | detailcraft | 121 | 44% | 68 |
| `erection.js` | detailcraft | 244 | 75% | 61 |
| `bend.js` | detailcraft | 108 | 23% | 57 |
| `loose-joints.js` | detailcraft | 72 | 0% | 55 |
| `rc/crossties.js` | detailcraft | 49 | 0% | 49 |

## takeoffcraft: the 25 largest gaps

| Module | Applications | Function lines | Matched | Unmatched lines |
|---|---|---|---|---|
| `export.js` | takeoffcraft | 517 | 60% | 207 |
| `agents.js` | takeoffcraft | 301 | 41% | 178 |
| `model.js` | takeoffcraft | 1893 | 63% | 59 |
| `level.js` | takeoffcraft | 208 | 91% | 18 |
| `modeltakeoff/read.js` | takeoffcraft | 141 | 91% | 10 |
| `clipboard.js` | takeoffcraft | 148 | 97% | 1 |
| `usd-takeoffcraft.js` | takeoffcraft | 1 | 0% | 1 |
| `snap.js` | takeoffcraft | 24 | 96% | 1 |
| `cadgeom.js` | takeoffcraft | 151 | 100% | 0 |
| `scene3d.js` | takeoffcraft | 103 | 100% | 0 |
| `supply.js` | takeoffcraft | 177 | 100% | 0 |
| `countmarker.js` | takeoffcraft | 101 | 100% | 0 |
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
| `formula.js` | takeoffcraft | 119 | 100% | 0 |

## markupcraft: the 25 largest gaps

| Module | Applications | Function lines | Matched | Unmatched lines |
|---|---|---|---|---|
| `pdf-write.js` | markupcraft | 230 | 55% | 104 |
| `base-edit.js` | markupcraft | 555 | 79% | 62 |
| `pdf-read.js` | markupcraft | 317 | 86% | 44 |
| `bcf.js` | markupcraft | 113 | 71% | 33 |
| `private-notes.js` | markupcraft | 58 | 50% | 24 |
| `forms.js` | markupcraft | 194 | 90% | 20 |
| `tasks.js` | markupcraft | 229 | 90% | 18 |
| `review-link.js` | markupcraft | 48 | 71% | 9 |
| `slip.js` | markupcraft | 67 | 94% | 4 |
| `shapes.js` | markupcraft | 186 | 99% | 1 |
| `model.js` | markupcraft | 280 | 97% | 1 |
| `textsearch.js` | markupcraft | 38 | 97% | 1 |
| `pages.js` | markupcraft | 156 | 100% | 0 |
| `rotate.js` | markupcraft | 97 | 100% | 0 |
| `batchlink.js` | markupcraft | 55 | 76% | 0 |
| `holes.js` | markupcraft | 58 | 100% | 0 |
| `redline.js` | markupcraft | 48 | 100% | 0 |
| `titleblock.js` | markupcraft | 79 | 100% | 0 |
| `font.js` | markupcraft | 57 | 100% | 0 |
| `summary.js` | markupcraft | 10 | 90% | 0 |
| `link.js` | markupcraft | 20 | 100% | 0 |
| `spaces.js` | markupcraft | 16 | 100% | 0 |
| `legend.js` | markupcraft | 18 | 100% | 0 |
| `changes.js` | markupcraft | 75 | 100% | 0 |
| `xlsx.js` | markupcraft | 1 | 100% | 0 |
