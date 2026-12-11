# CadCraft Studio on SerenityOS

Studio is the start screen that lists the apps and opens them. On SerenityOS it is part of the one program that
carries all eight apps (`cadcraft-egui`, see [`../apps/`](../apps/)): start it with no arguments.

![The start screen in a SerenityOS guest](shots/start-screen.png)

The picture is from a QEMU guest on 2026-12-11, from the installed test package `0.14.0-test.9`.

## What is there

The page follows the hub of CadCraft Studio 0.14.0:

- **Your apps**: a tile for each of the eight apps with its name, the installed version, what it is for and an Open
  button. Open starts the app on its sample or, where there is none, asks for a file. CadCraft's tile also has New
  drawing. Seen working in a guest: the page itself and ModelCraft's Open. The other tiles' buttons were not clicked
  in a guest.
- **Recent files**, with a filter for each kind of file.
- **Open a file**, **Help** (four folded topics, the tour, a link to the tutorials) and **What's new**.
- **Updates** says why there is no check: this build has no updater.

The code is `crates/ui-egui/src/hub.rs` (the page) and `crates/ui-egui/src/hubupdates.rs` (the update-status model,
with tests whose expected values come from Studio's own module). The words are Studio's own catalogue:
`assets/lang/studio/`.

## What is not there

Everything in the 0.14.0 hub that needs an account, the website or the desktop shell: the add-ons line, sign-in,
cloud files, live sessions, news posts and "Connect your AI". This build has no account, no network client and no
shell behind it.

The version on the tiles is the version of the install. It does not mean each app has every feature of 0.14.0: see
[`../apps/`](../apps/).
