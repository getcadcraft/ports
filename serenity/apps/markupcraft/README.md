# MarkupCraft

Drawing review and markup. This directory is MarkupCraft's own code: its engine and its files, with no window in it.

| Directory | What it is |
|---|---|
| [`markup/`](markup/) | the engine: the markup store with undo, shapes, geometry |
| [`io-markup/`](io-markup/) | reading and writing PDF with annotations |

MarkupCraft's interface (panels, tools, ribbon) is in [`studio/ui-egui`](../../studio/ui-egui/), with the interface of the
other apps; the code it shares with them is in [`lib/`](../../lib/). State on SerenityOS: [`../README.md`](../README.md).

State: the 0.14.0 forward-port is merged ([`docs/forward-port-markupcraft-0.14.md`](../../docs/forward-port-markupcraft-0.14.md),
[`docs/suite-0.14.md`](../../docs/suite-0.14.md)). The 0.16.0 gap pass added MRK-001–008 and 010–015 (engine and UI), so
the MarkupCraft 0.16.0 queue is complete ([`docs/gaps.md`](../../docs/gaps.md), "Against 0.16.0"). Honest gaps remain
there: no microphone capture or audio playback in the egui shell, no image clipboard service, PDF flattening
differences, and some browser-only parts not built ([`docs/worklist-0.16/markupcraft.md`](../../docs/worklist-0.16/markupcraft.md)).
