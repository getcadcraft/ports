# MarkupCraft

Drawing review and markup. This directory is MarkupCraft's own code: its engine and its files, with no window in it.

| Directory | What it is |
|---|---|
| [`markup/`](markup/) | the engine: the markup store with undo, shapes, geometry |
| [`io-markup/`](io-markup/) | reading and writing PDF with annotations |

MarkupCraft's interface (panels, tools, ribbon) is in [`studio/ui-egui`](../../studio/ui-egui/), with the interface of the
other apps; the code it shares with them is in [`lib/`](../../lib/). State on SerenityOS: [`../README.md`](../README.md).

MarkupCraft here is at the level it was ported at, from the 0.5 app: see [`docs/roadmap.md`](../../docs/roadmap.md).
