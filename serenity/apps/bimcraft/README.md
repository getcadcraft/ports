# BimCraft

BIM review and editing. This directory is BimCraft's own code: its engine and its files, with no window in it.

| Directory | What it is |
|---|---|
| [`bim/`](bim/) | the engine: property index, find, quantities |
| [`dwgview/`](dwgview/) | the extras of BimCraft's DWG view, such as the equipment schedule |

BimCraft's interface (panels, tools, ribbon) is in [`studio/ui-egui`](../../studio/ui-egui/), with the interface of the
other apps; the code it shares with them is in [`lib/`](../../lib/). State on SerenityOS: [`../README.md`](../README.md).

State: the 0.14.0 forward-port is merged ([`docs/forward-port-bimcraft-0.14.md`](../../docs/forward-port-bimcraft-0.14.md),
[`docs/suite-0.14.md`](../../docs/suite-0.14.md)). The 0.16.0 gap pass added BIM-001–009: family-model, family-edit (1/2
and 2/2), drafting (1/2 and 2/2), family-ops (1/2 and 2/2) and analysis-bim 1/2
([`docs/gaps.md`](../../docs/gaps.md), "Against 0.16.0"). Open: analysis-bim 2/2 and later modules
([`docs/worklist-0.16/bimcraft.md`](../../docs/worklist-0.16/bimcraft.md)); [`docs/gaps.md`](../../docs/gaps.md).
