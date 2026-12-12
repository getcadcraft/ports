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

Two things are needed: the CadCraft package, and a SerenityOS disk image to install it into.

**1. The package.** None has been published yet, so today it has to be built, and a clone alone cannot build it:
the build machine (Linux) needs a setup that is made once. On a machine without it, `tools/port/release.sh` stops at
the first missing piece ("no SerenityOS sysroot at ..."). To see everything a machine has and lacks:

```sh
git clone https://github.com/getcadcraft/ports
cd ports/serenity
tools/port/provision/check.sh      # each piece: ok, or MISSING with the command that makes it
```

The setup is SerenityOS built from source at a pinned commit, a Rust toolchain with a patched standard library,
and LLVM, libc++ and Mesa built for SerenityOS: the pieces and their order are in
[`tools/port/provision/README.md`](tools/port/provision/README.md), then
[`tools/port/softgl/build.sh`](tools/port/softgl/build.sh). On the machine the packages are built on it takes 9.6 GB.
That machine was set up by hand before the `provision` scripts existed; the scripts are a contributor's and have not
been run from nothing there. Once the setup is in place:

```sh
tools/port/release.sh 0.14.0       # builds both programs and dist/cadcraft-serenity-0.14.0-x86_64-serenity.tar.gz
```

Measured on 2026-12-11 on that machine, from a fresh clone of this repository: 287 s at 8 jobs for both programs, the
package (65 MB) and a start of each program in the test image. `OSMESA_DIR` was set, because Mesa is built in a
different folder there than `softgl/build.sh` uses.

**2. Install it into a SerenityOS disk image** (the image is written in place; nothing is compiled):

```sh
packaging/serenity/install-into-image.sh --image disk.ext2 \
    --tarball dist/cadcraft-serenity-0.14.0-x86_64-serenity.tar.gz
```

**3. Start SerenityOS from that image** the way you usually do.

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
