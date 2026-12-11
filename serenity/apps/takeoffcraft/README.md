# TakeoffCraft

Quantity takeoff and estimating. This directory is TakeoffCraft's own code: its engine and its files, with no window in it.

| Directory | What it is |
|---|---|
| [`takeoff/`](takeoff/) | the engine: units, formulas, the takeoff model, bids |
| [`io-takeoff/`](io-takeoff/) | TakeoffCraft's files: spreadsheets, exports, PDF marks |

TakeoffCraft's interface (panels, tools, ribbon) is in [`studio/ui-egui`](../../studio/ui-egui/), with the interface of the
other apps; the code it shares with them is in [`lib/`](../../lib/). State on SerenityOS: [`../README.md`](../README.md).

TakeoffCraft here is at the level it was ported at, from the 0.5 app: see [`docs/roadmap.md`](../../docs/roadmap.md).
