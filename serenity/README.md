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

The same workspace also builds for Linux, Windows, macOS and the browser (WebAssembly + WebGPU). The tests and the
quality gate run there. Browser preview: https://rust.getcadcraft.com (unlisted).

Status of the Rust version as a whole: [ROADMAP.md](ROADMAP.md) and [docs/roadmap.md](docs/roadmap.md).

## Clone and run

```sh
git clone https://github.com/getcadcraft/ports
cd ports/serenity
```

**On Linux, Windows or macOS** (needs Rust; the version is pinned in `rust-toolchain.toml`):

```sh
cargo run --release -p cadcraft            # CadCraft Studio: the start screen and all eight apps
cargo run --release -p cadcraft -- plan.dwg   # open a file
```

**For SerenityOS** the programs are built on Linux for the SerenityOS target, packaged, and installed into a
SerenityOS disk image. SerenityOS cannot build them itself. A machine is set up once (the Rust toolchain for the
target, a SerenityOS build, software OpenGL: [`tools/port/RELEASE.md`](tools/port/RELEASE.md)), and then:

```sh
tools/port/release.sh 0.14.0     # build both programs, package them, start them in the test images
packaging/serenity/install-into-image.sh --image disk.ext2 --tarball dist/cadcraft-serenity-0.14.0-x86_64-serenity.tar.gz
```

Inside SerenityOS: `cadcraft-egui` (Studio and all the apps) or `cadcraft-serenity` (CadCraft alone), or the Start
menu under Graphics.

## Install

Precompiled builds, so using CadCraft needs no toolchain: [packaging/README.md](packaging/README.md).

- **Linux**: `cadcraft-<version>-linux-<arch>.tar.gz` - extract and run `sh install.sh --user` (or with `sudo` for
  `/usr/local`).
- **Windows**: portable zip, or the setup wizard when the release has one.
- **macOS**: `CadCraft.app` in a `.dmg`.
- **SerenityOS**: a prebuilt x86_64-serenity tarball. Install it into a disk image from any host with
  `packaging/serenity/install-into-image.sh` (no SerenityOS source tree, no compiler, no rebuild), or as root inside
  Serenity with the package's `install.sh`; the Start menu entry appears under Graphics, and both write the
  `/usr/Ports/installed.db` line that `PackageManager -l` lists.

No release has been published yet, and the tree has no workflow that publishes one; the browser build is the
preview above.

## Build

```sh
cargo xtask ci                 # the quality gate
cargo run -p cadcraft-cli -- info drawing.dwg
```

The toolchain is pinned in `rust-toolchain.toml`. Agents: read [AGENTS.md](AGENTS.md).

## Licence

Apache-2.0. See [LICENSE](LICENSE), [NOTICE](NOTICE) and [THIRD_PARTY.md](THIRD_PARTY.md).
