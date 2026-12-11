# CadCraft ports

[CadCraft](https://getcadcraft.com) on platforms the main apps do not reach. One directory per platform.

| Platform | Directory | State (2026-12-11) |
|---|---|---|
| [SerenityOS](https://serenityos.org) | [`serenity/`](serenity/) | CadCraft Studio's start screen and all eight apps run as one native program. CadCraft carries chosen parts of 0.14.0; the other seven apps are at the level they were ported at. Test builds only: no release has been published. |

Inside a platform's directory:

| Directory | What it lists |
|---|---|
| [`serenity/studio/`](serenity/studio/) | CadCraft Studio: the start screen that opens the apps |
| [`serenity/apps/`](serenity/apps/) | the eight apps and the programs that carry them |
| [`serenity/addons/`](serenity/addons/) | add-ons (none ported yet) |

## Where this came from

This repository continues `getcadcraft/cadcraft-rust`. Its whole history is here: the same commits, with the same
authors and dates. Until 2026-12-11 the tree sat at the top of that repository; commit `REPO.1` moved it under
`serenity/` without changing a file, so `git log --follow` and `git blame` reach the earlier history.

## Licence

Apache-2.0. See [LICENSE](LICENSE), and [`serenity/NOTICE`](serenity/NOTICE) and
[`serenity/THIRD_PARTY.md`](serenity/THIRD_PARTY.md) for what the builds include.
