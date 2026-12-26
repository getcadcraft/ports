# The apps on SerenityOS

All eight CadCraft apps run on SerenityOS inside one program, `cadcraft-egui` (in [`../studio/`](../studio/)). A second program,
`cadcraft-serenity`, is CadCraft alone as a plain `LibGUI` window drawn on the CPU.

State on 2026-12-26. "Seen running" means started in a QEMU guest and looked at; it is not a test of every tool. The
guest runs below are from earlier dates; the 0.14 and 0.16.0 forward-port work is recorded in the linked docs and in
[`docs/suite-0.14.md`](../docs/suite-0.14.md) and [`docs/suite-0.16.md`](../docs/suite-0.16.md).

| App | What it is | Seen running on SerenityOS | Level |
|---|---|---|---|
| CadCraft | 2D drafting and 3D modeling | 2026-12-11: new drawing, the PRO-cad1 ribbon, and the 0.14.0 commands READYOUTLINE, QRCODE, POLYGON Star, COPY Divide and LAYWALK typed at the command line | the 0.12.1 slices, the chosen 0.14.0 slices ([`docs/forward-port-0.14.0.md`](../docs/forward-port-0.14.0.md)) the 0.14.2 slices ([`docs/forward-port-0.14.2.md`](../docs/forward-port-0.14.2.md); the hole notes typed in a guest 2026-12-13) the 0.15.0 slices ([`docs/forward-port-0.15.0.md`](../docs/forward-port-0.15.0.md); not yet typed in a guest) and the chosen 0.16.0 slices ([`docs/forward-port-0.16.0.md`](../docs/forward-port-0.16.0.md)); the nine FP17 core modules (`classes`, `standards`, `tables-cad`, `hatch-gradient`, `diagram`, `pdf-vector`, `ole`, `metafile`, `hosted-client`), as libraries with no commands or dialogs yet; CAD-012–015 (libitem and arrays); open items in [`docs/gaps.md`](../docs/gaps.md) and [`docs/port-worklist-0.16.md`](../docs/port-worklist-0.16.md) |
| ModelCraft | 3D modeling for design | 2026-12-11: opened on its sample from its tile on the start screen | 0.14.0 forward-port ([`docs/forward-port-modelcraft-0.14.md`](../docs/forward-port-modelcraft-0.14.md)); merged on `feat/fp-suite-0.14`; 0.16.0 gap pass MOC-001–012 (print-split, model, block-build, channel-route, OpenUSD, mold, lamp, photo-match, scatter, comp-attrs); the queue continues at MOC-013 ([`docs/worklist-0.16/modelcraft.md`](../docs/worklist-0.16/modelcraft.md)); open items in [`docs/gaps.md`](../docs/gaps.md) |
| BimCraft | BIM review and editing | 2026-12-06: its sample, drawn in a guest by the interface running without a window; not looked at in the window | 0.14.0 forward-port ([`docs/forward-port-bimcraft-0.14.md`](../docs/forward-port-bimcraft-0.14.md)); merged on `feat/fp-suite-0.14`; 0.16.0 gap pass BIM-001–009 (family-model, family-edit, drafting, family-ops, analysis-bim 1/2); analysis-bim 2/2 and later modules remain ([`docs/worklist-0.16/bimcraft.md`](../docs/worklist-0.16/bimcraft.md)); open items in [`docs/gaps.md`](../docs/gaps.md) |
| CivilCraft | Civil and site design | 2026-12-06: its sample, drawn in a guest by the interface running without a window; not looked at in the window | 0.14.0 forward-port ([`docs/forward-port-civilcraft-0.14.md`](../docs/forward-port-civilcraft-0.14.md)); merged on `feat/fp-suite-0.14`; 0.16.0 gap pass CIV-001–004, 006–012, 017 (landxml, geotech, parcels, erosion, ifc-civil-model, ifc-civil-corridors, site3d-landscape, river, river-solve, river-structures, measure-tools); open items in [`docs/worklist-0.16/civilcraft.md`](../docs/worklist-0.16/civilcraft.md) and [`docs/gaps.md`](../docs/gaps.md) |
| DetailCraft | Steel and rebar detailing | 2026-12-06: its sample, drawn in a guest by the interface running without a window; not looked at in the window | 0.14.0 forward-port ([`docs/forward-port-detailcraft-0.14.md`](../docs/forward-port-detailcraft-0.14.md)); merged on `feat/fp-suite-0.14`; 0.16.0 gap pass DET-003, 007–009, 013, 014, 017–019, 022: DET-022 ends the non-UI queue and only UI slices remain ([`docs/worklist-0.16/detailcraft.md`](../docs/worklist-0.16/detailcraft.md)); open items in [`docs/gaps.md`](../docs/gaps.md) |
| PartCraft | Parametric parts and assemblies | 2026-12-06: its sample, drawn in a guest by the interface running without a window; not looked at in the window | 0.14.0 forward-port ([`docs/forward-port-partcraft-0.14.md`](../docs/forward-port-partcraft-0.14.md)); merged on `feat/fp-suite-0.14`; 0.16.0 gap pass PAR-001–012 (ws-manufacture 1–6/6, sheet-mesh 1–5/5 with join/seam, manifold offset and slice); open items in [`docs/worklist-0.16/partcraft.md`](../docs/worklist-0.16/partcraft.md) and [`docs/gaps.md`](../docs/gaps.md) |
| MarkupCraft | Drawing review and markup | 2026-12-06: a PDF opened in the window | 0.14.0 forward-port ([`docs/forward-port-markupcraft-0.14.md`](../docs/forward-port-markupcraft-0.14.md)); merged on `feat/fp-suite-0.14`; 0.16.0 gap pass MRK-001–008, 010–015: the 0.16.0 queue is complete (engine and UI; honest gaps in [`docs/gaps.md`](../docs/gaps.md)); [`docs/worklist-0.16/markupcraft.md`](../docs/worklist-0.16/markupcraft.md) |
| TakeoffCraft | Quantity takeoff and estimating | 2026-12-06: a PDF opened in the window | 0.14.0 forward-port ([`docs/forward-port-takeoffcraft-0.14.md`](../docs/forward-port-takeoffcraft-0.14.md)); merged on `feat/fp-suite-0.14`; 0.16.0 gap pass TAK-001–007: the 0.16.0 queue is complete (engine, review fixes and UI; honest gaps in [`docs/gaps.md`](../docs/gaps.md)); [`docs/worklist-0.16/takeoffcraft.md`](../docs/worklist-0.16/takeoffcraft.md) |

Also checked in a guest on 2026-12-06, in the all-apps program: Open and Save through SerenityOS's own file dialogs
(a saved drawing was a valid DWG), the clipboard, the keyboard and resizing the window.

What each app's 0.14.0 forward-port covers is in its linked `forward-port-*-0.14.md` plan and in
[`docs/gaps.md`](../docs/gaps.md); the 0.14.0 merge stack and current integration verification state are in
[`docs/suite-0.14.md`](../docs/suite-0.14.md), and the 0.16.0 gap pass's in [`docs/suite-0.16.md`](../docs/suite-0.16.md).
The start screen shows the install's version, 0.16.0, on every tile.

![CadCraft in a SerenityOS guest: a star and a QR code drawn with 0.14.0's commands](../docs/shots/serenity-cadcraft.png)

![ModelCraft in a SerenityOS guest, opened from the start screen](../docs/shots/serenity-modelcraft.png)

## Starting them

```sh
cadcraft-egui            # the start screen (CadCraft Studio)
cadcraft-egui --new      # CadCraft on a new drawing
cadcraft-egui --model    # ModelCraft on its sample
cadcraft-serenity        # the CadCraft-only window
```

## The code in this directory

One directory per app, holding that app's engine and its files:

| Directory | App |
|---|---|
| [`cadcraft/`](cadcraft/) | CadCraft, and the CadCraft-only SerenityOS program `cadcraft-serenity` (needs a SerenityOS with the LibGfx rotated-text patch: [`tools/port/RELEASE.md`](../tools/port/RELEASE.md)) |
| [`modelcraft/`](modelcraft/) | ModelCraft |
| [`bimcraft/`](bimcraft/) | BimCraft |
| [`civilcraft/`](civilcraft/) | CivilCraft |
| [`detailcraft/`](detailcraft/) | DetailCraft |
| [`partcraft/`](partcraft/) | PartCraft |
| [`markupcraft/`](markupcraft/) | MarkupCraft |
| [`takeoffcraft/`](takeoffcraft/) | TakeoffCraft |

The apps do not have a window each. Their interface is one crate, [`studio/ui-egui`](../studio/ui-egui/), and the
program that shows it is in [`../studio/`](../studio/). Code that more than one app uses is in [`../lib/`](../lib/).
