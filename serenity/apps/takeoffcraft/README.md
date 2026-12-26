# TakeoffCraft

Quantity takeoff and estimating. This directory is TakeoffCraft's own code: its engine and its files, with no window in it.

| Directory | What it is |
|---|---|
| [`takeoff/`](takeoff/) | the engine: units, formulas, the takeoff model, bids |
| [`io-takeoff/`](io-takeoff/) | TakeoffCraft's files: spreadsheets, exports, PDF marks |

TakeoffCraft's interface (panels, tools, ribbon) is in [`studio/ui-egui`](../../studio/ui-egui/), with the interface of the
other apps; the code it shares with them is in [`lib/`](../../lib/). State on SerenityOS: [`../README.md`](../README.md).

State: the 0.14.0 forward-port is merged ([`docs/forward-port-takeoffcraft-0.14.md`](../../docs/forward-port-takeoffcraft-0.14.md),
[`docs/suite-0.14.md`](../../docs/suite-0.14.md)). The 0.16.0 gap pass added TAK-001–007 (engine, review fixes and UI),
so the TakeoffCraft 0.16.0 queue is complete ([`docs/gaps.md`](../../docs/gaps.md), "Against 0.16.0"; honest gaps are
recorded there; [`docs/worklist-0.16/takeoffcraft.md`](../../docs/worklist-0.16/takeoffcraft.md)).
