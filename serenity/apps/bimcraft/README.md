# BimCraft

BIM review and editing. This directory is BimCraft's own code: its engine and its files, with no window in it.

| Directory | What it is |
|---|---|
| [`bim/`](bim/) | the engine: property index, find, quantities |
| [`dwgview/`](dwgview/) | the extras of BimCraft's DWG view, such as the equipment schedule |

BimCraft's interface (panels, tools, ribbon) is in [`studio/ui-egui`](../../studio/ui-egui/), with the interface of the
other apps; the code it shares with them is in [`lib/`](../../lib/). State on SerenityOS: [`../README.md`](../README.md).

BimCraft here is at the level it was ported at, from the 0.5 app: see [`docs/roadmap.md`](../../docs/roadmap.md).
