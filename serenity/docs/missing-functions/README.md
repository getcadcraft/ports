# Missing functions: what the Rust port lacks, function by function

One CSV per application (`cadcraft`, `bimcraft`, `civilcraft`, `detailcraft`, `markupcraft`, `modelcraft`, `partcraft`, `takeoffcraft`) and `shared` (modules that several applications ship byte for byte). Columns: `module` (path under the application's `app/` folder), `function`, `lines` (its size in the JavaScript), `apps` (which applications ship the module).

**Baseline: the 0.17.0 release of each application**, compared on 2026-12-28 with the Rust tree after port waves 1 and 2. A function is listed when no Rust function has its name (camelCase to snake_case). That is name matching: a function that exists as a method or under another name is still listed, and a listed function is not proof that a feature is missing. Browser-only (UI) modules are not listed.

`ledger-wave2.csv` records what port wave 2 decided for each row of the earlier (0.16.0) ModelCraft, DetailCraft, MarkupCraft and TakeoffCraft lists: `ported` (written, tested against the JavaScript run under node), `exists` (already in Rust under another name), `ui` (needs the browser) or `blocked` (stands on a named module that is not in the tree).

Module-level table: `../port-worklist-all-apps-0.17.md` and `.csv`. The open work is tracked on getcadcraft.com/roadmap-issues (rows SP.20 to SP.28).

## Port wave 3 (2026-12-28 to 2026-12-29)

Wave 3 ported against the 0.17.0 releases; `ledger-wave3.csv` (4,532 rows: module, function, status, path or reason, slice) records
what each slice decided: 3,975 `ported`, 82 `exists` (already in Rust under another name), 71 `ui`, 391 `blocked` on a named piece
(OpenCascade, the manifold engine, the SMLib wasm engine, a file format reader not yet ported) and 13 left `todo`. Where two slices
touched a row, the later slice's status stands, except that a `ported` row is never downgraded. After the wave the lists above were
regenerated: 21,251 functions by name matching before, 16,450 after (PartCraft 7,262 to 5,784; BimCraft 5,879 to 4,988; shared 3,500
to 2,738; CadCraft 2,320 to 1,803; CivilCraft 1,021 to 559; ModelCraft 458 to 443; DetailCraft 381 to 75). A name match proves no
behaviour and a miss proves no gap: many of the rows still listed are methods, closures or functions under another name, and many
rows in the ledger as `ported` were ported under a new name, so the lists are regenerated from names, not from the ledger.

## Port wave 4 (2026-12-29)

`ledger-wave3b.csv` (1,801 rows: module, function, status, path or reason, slice) records what the twelve slices of wave 4
decided against the 0.17.0 releases: 1,338 `ported`, 54 `exists`, 52 `ui`, 357 `blocked` on a named piece. Slice names: `p1` to `p4`
PartCraft, `b1` to `b3` BimCraft, `s1` and `s2` shared, `c1` and `c2` CadCraft, `v1` CivilCraft. The lists above were regenerated
afterwards: 16,450 functions before, 14,840 after, by name matching (so the same caveats as for wave 3 hold). Four expected values
in the CadCraft `walk` and `drawing-content` oracles (`checkNoLoop`, `mm2`, `pdfOut`, `tooSmall`) were reasoned from the JavaScript
and not run under node; wave 5 ran all four under node against the 0.17.0 JavaScript (they matched, except that `pdfOut` turned an array `layers` value into `{}`, now fixed).

## Port wave 5 (2026-12-29)

`ledger-wave4.csv` (3,005 rows: module, function, status, path or reason, slice; a function two slices touched appears once with
the better status) records what the 30 slices of wave 5 decided against the 0.17.0 releases: 2,384 `ported`, 165 `exists`,
70 `ui`, 386 `blocked` on a named piece. Slice names: `p1` to `p7` PartCraft, `b1` to `b6` BimCraft, `s1` to `s6` shared, `c1` to
`c4` CadCraft, `v1` to `v4` CivilCraft, `d1` to `d3` DetailCraft and ModelCraft. The lists above were regenerated afterwards:
14,840 functions before, 12,776 after, by name matching (the same caveats as for waves 3 and 4: a name match proves no behaviour,
and a miss proves no gap). Each ported module has a test against the 0.17.0 JavaScript run under node (the solids on the real
manifold-3d 3.5.4 build). The blocked rows still name their missing piece; the largest are the PartCraft kernel (`Ctx` with the
part-links and names tracking, the 0.17 shell, draft and up-to-curved paths, `readPart`), the DetailCraft shop and drawing
sheet builders (`drawPart`, `cornerBlock`, `saddleSheets`, `bentPrims`, `view3d`), the BimCraft 0.17 family reader and views,
the CivilCraft IFC native reader and `landXmlOf`, CadCraft `GRREAD` (it needs a new prompt kind in the studio crates) and
about 250 unledgered ModelCraft rows.


## Port wave 6 (2026-12-31)

`ledger-wave5.csv` (1,819 rows: module, function, status, path or reason, slice; a function two slices touched appears once with
the better status) records what the 26 slices of wave 6 decided against the 0.17.0 releases: 1,172 `ported`, 59 `exists`, 27 `ui`,
561 `blocked`. Slice names: `p1` to `p6` PartCraft, `k1` to `k3` the PartCraft kernel, `b1` to `b6` BimCraft, `s1` to `s4` shared, `c1`
and `c2` CadCraft, `v1` to `v3` CivilCraft, `d1` and `d2` DetailCraft and ModelCraft. A blocked row says either which piece is
missing or that the slice ran out of budget before it (`not reached`); the second kind is not a real blocker. The lists above were
regenerated afterwards: 12,776 functions before, 11,553 after, by name matching (the same caveats as before: a name match proves no
behaviour, and a miss proves no gap). Each ported module has a test against the 0.17.0 JavaScript run under node, with its generator
script committed next to its data. The largest open pieces are the PartCraft kernel, the IFC writer and alignment writer, the DetailCraft
shop and field-detail builders, the BCF 3.0 rewrite, the CivilCraft V1 module list and about 150 undecided modules per PartCraft slice list.
