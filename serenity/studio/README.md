# CadCraft Studio on SerenityOS

This directory is Studio's code: the window, the start screen, the interface of every app, and the programs you run.

| Directory | What it is |
|---|---|
| [`cadcraft-egui-serenity/`](cadcraft-egui-serenity/) | the program for SerenityOS, `cadcraft-egui`: the start screen and all eight apps in a `LibGUI` window on software OpenGL (Mesa) |
| [`cadcraft/`](cadcraft/) | the same program for Linux, Windows and macOS, `cadcraft` |
| [`cadcraft-web/`](cadcraft-web/) | the same in the browser (WebGPU) |
| [`cadcraft-cli/`](cadcraft-cli/) | `cadcraft-cli`: reads, converts and measures files without a window |
| [`cadcraft-shot/`](cadcraft-shot/) | `cadcraft-shot`: screenshots and frame times of the interface without a display |
| [`ui-egui/`](ui-egui/) | the interface: the start screen (`src/hub.rs`), the ribbon, and every app's panels and tools |
| [`ribbon/`](ribbon/) | the commands the toolbar, the ribbon and the SerenityOS window share |
| [`serenity-gui/`](serenity-gui/) | the SerenityOS side: the CPU raster and the bridge to `LibGUI` |
| [`osmesa/`](osmesa/) | a graphics device on Mesa's off-screen software OpenGL |
| [`live/`](live/) | Studio Live, the co-editing protocol |
| [`mcp/`](mcp/) | tools for AI assistants and scripts |
| [`recovery/`](recovery/) | recovery copies of unsaved work |
| [`video/`](video/) | WebM video from frames |

Each app's own engine and files are in [`../apps/`](../apps/); what they share is in [`../lib/`](../lib/).

## The start screen

Studio is the start screen that lists the apps and opens them. On SerenityOS it is part of the one program that
carries all eight apps, `cadcraft-egui`: start it with no arguments.

![The start screen in a SerenityOS guest](../docs/shots/serenity-start-screen.png)

The picture is from a QEMU guest on 2026-12-11, from the installed test package `0.14.0-test.9`.

## What is there

The page follows the hub of CadCraft Studio 0.14.0:

- **Your apps**: a tile for each of the eight apps with its name, the installed version (0.16.0 today), what it is for
  and an Open button. Open starts the app on its sample or, where there is none, asks for a file. CadCraft's tile also
  has New drawing; MarkupCraft's also has Start with a blank page. Seen working in a guest: the page itself and
  ModelCraft's Open. The other tiles' buttons were not clicked in a guest.
- **Recent files**, with a filter for each kind of file.
- **Open a file**, **Help** (four folded topics, the tour, a link to the tutorials) and **What's new**.
- **Updates** says why there is no check: this build has no updater.

The code is `ui-egui/src/hub.rs` (the page) and `ui-egui/src/hubupdates.rs` (the update-status model,
with tests whose expected values come from Studio's own module). The words are Studio's own catalogue:
`assets/lang/studio/`.

## What is not there

Everything in the 0.14.0 hub that needs an account, the website or the desktop shell: the add-ons line, sign-in,
cloud files, live sessions, news posts and "Connect your AI". This build has no account, no network client and no
shell behind it.

The version on the tiles is the version of the install. It does not mean each app has every feature of 0.16.0: see
[`../apps/`](../apps/).
