# PartCraft

Parametric parts and assemblies. This directory is PartCraft's own code: its engine and its files, with no window in it.

| Directory | What it is |
|---|---|
| [`part/`](part/) | the engine: the part document, parameters and configurations, sketches |

PartCraft's interface (panels, tools, ribbon) is in [`studio/ui-egui`](../../studio/ui-egui/), with the interface of the
other apps; the code it shares with them is in [`lib/`](../../lib/). State on SerenityOS: [`../README.md`](../README.md).

State: the 0.14.0 forward-port is merged ([`docs/forward-port-partcraft-0.14.md`](../../docs/forward-port-partcraft-0.14.md),
[`docs/suite-0.14.md`](../../docs/suite-0.14.md)). The 0.16.0 gap pass added PAR-001–012: ws-manufacture 1–6/6,
sheet-mesh 1–5/5 plus join and seam, and the manifold offset and slice ([`docs/gaps.md`](../../docs/gaps.md),
"Against 0.16.0"). Open: the remaining sheet-mesh installers (sheetjog, bend, corner, rip, form, convert), sheet-form
geometry, `outlineRectangle`, `Manifold::Project`, hardware, cam-paths and the ws-manufacture panels
([`docs/worklist-0.16/partcraft.md`](../../docs/worklist-0.16/partcraft.md)).
