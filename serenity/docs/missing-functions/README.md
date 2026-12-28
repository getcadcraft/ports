# Missing functions: what the Rust port lacks, function by function

One CSV per application (`cadcraft`, `bimcraft`, `civilcraft`, `detailcraft`, `markupcraft`, `modelcraft`, `partcraft`, `takeoffcraft`) and `shared` (modules that several applications ship byte for byte). Columns: `module` (path under the application's `app/` folder), `function`, `lines` (its size in the JavaScript), `apps` (which applications ship the module).

**Baseline: the 0.17.0 release of each application**, compared on 2026-12-28 with the Rust tree after port waves 1 and 2. A function is listed when no Rust function has its name (camelCase to snake_case). That is name matching: a function that exists as a method or under another name is still listed, and a listed function is not proof that a feature is missing. Browser-only (UI) modules are not listed.

`ledger-wave2.csv` records what port wave 2 decided for each row of the earlier (0.16.0) ModelCraft, DetailCraft, MarkupCraft and TakeoffCraft lists: `ported` (written, tested against the JavaScript run under node), `exists` (already in Rust under another name), `ui` (needs the browser) or `blocked` (stands on a named module that is not in the tree).

Module-level table: `../port-worklist-all-apps-0.17.md` and `.csv`. The open work is tracked on getcadcraft.com/roadmap-issues (rows SP.20 to SP.28).
