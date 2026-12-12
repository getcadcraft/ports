# CadCraft on SerenityOS

[CadCraft](https://getcadcraft.com) for [SerenityOS](https://serenityos.org): CadCraft Studio's start screen and all
eight apps as one native program, built from a Rust version of the apps. CadCraft itself is the JavaScript build;
this is a port, and it does not have everything the apps have.

| | |
|---|---|
| [`studio/`](studio/) | CadCraft Studio: the start screen, the interface of every app, and the programs you run |
| [`apps/`](apps/) | the eight apps, one directory each: their engines and their files |
| [`lib/`](lib/) | what the apps share: math, the display model, the DWG, IFC and SketchUp readers |
| [`addons/`](addons/) | add-ons (none ported yet) |
| [`tools/port/`](tools/port/) | building for SerenityOS: the target, the toolchain, the OS build, software OpenGL, the release script |
| [`packaging/serenity/`](packaging/serenity/) | the package, its installers and the SerenityOS port recipe |
| [`docs/`](docs/) | plans, gaps and progress; start with [`docs/gaps.md`](docs/gaps.md) |

State on 2026-12-11: version 0.14.0, meaning CadCraft carries chosen parts of the 0.14.0 release
([`docs/forward-port-0.14.0.md`](docs/forward-port-0.14.0.md)). Test packages have been built and run in guests; no
release has been published. What a release takes is in [`tools/port/RELEASE.md`](tools/port/RELEASE.md).

The programs are built on Linux and tested there; SerenityOS cannot build them itself.

Status of the Rust version as a whole: [ROADMAP.md](ROADMAP.md) and [docs/roadmap.md](docs/roadmap.md).

## Clone and run

No built package has been published yet, so today running CadCraft on SerenityOS means building the package first.
The build machine is Linux and is set up once: the Rust toolchain for SerenityOS, a SerenityOS build, and software
OpenGL ([`tools/port/RELEASE.md`](tools/port/RELEASE.md), "Setting a machine up"). Then:

```sh
git clone https://github.com/getcadcraft/ports
cd ports/serenity

# 1. build both programs and the package: dist/cadcraft-serenity-0.14.0-x86_64-serenity.tar.gz
tools/port/release.sh 0.14.0

# 2. install the package into your SerenityOS disk image (written in place; nothing is compiled)
packaging/serenity/install-into-image.sh --image disk.ext2 \
    --tarball dist/cadcraft-serenity-0.14.0-x86_64-serenity.tar.gz

# 3. start SerenityOS from that image the way you usually do
```

In SerenityOS, from the Start menu under Graphics or from Terminal:

| Start menu | Terminal | What opens |
|---|---|---|
| CadCraft Studio | `cadcraft-egui` | the start screen with all eight apps |
| | `cadcraft-egui plan.dwg` | the file, in the app that reads it |
| CadCraft | `cadcraft-serenity plan.dxf` | CadCraft alone |

CadCraft Studio draws with software OpenGL and takes some seconds to appear.

To try it without a SerenityOS setup of your own, the tree's test tool starts the image in QEMU (KVM needed), types
the command into Terminal, saves a screenshot, and with `--keep` leaves the system running with its screen on VNC
at `127.0.0.1:5990`:

```sh
tools/port/e2e.py --disk disk.ext2 --kernel Kernel --command /bin/cadcraft-egui \
    --no-canvas-check --shot studio.png --keep
```

Which SerenityOS commits this has run on, and what does not work there:
[`tools/port/RELEASE.md`](tools/port/RELEASE.md). The CadCraft-only program needs a SerenityOS with the LibGfx
patch in [`tools/port/`](tools/port/PAINTER-ROTATED-TEXT.md); CadCraft Studio does not.

## Install a built package

Once you have the package, installing needs no compiler and no SerenityOS source tree:
[`packaging/serenity/README.md`](packaging/serenity/README.md).

- **Into a disk image, from Linux**: `packaging/serenity/install-into-image.sh`, as in step 2. This is the normal
  way, because a running SerenityOS mounts `/bin` read-only.
- **Into a SerenityOS root you can write**: unpack the package and run its `./install.sh --root <dir>`.

Both write the `/usr/Ports/installed.db` line that `PackageManager -l` lists.

## Work on the code

```sh
cargo xtask ci                 # the quality gate; run it on Linux before a commit
```

The toolchain is pinned in `rust-toolchain.toml`. Agents: read [AGENTS.md](AGENTS.md).

## Licence

Apache-2.0. See [LICENSE](LICENSE), [NOTICE](NOTICE) and [THIRD_PARTY.md](THIRD_PARTY.md).
