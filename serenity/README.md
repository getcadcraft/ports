# CadCraft on SerenityOS

[CadCraft](https://getcadcraft.com) for [SerenityOS](https://serenityos.org): CadCraft Studio's start screen and all
eight apps as one native program, built from a Rust version of the apps. CadCraft itself is the JavaScript build;
this is a port, and it does not have everything the apps have.

| | |
|---|---|
| [`studio/`](studio/) | the start screen: what it has and what it leaves out |
| [`apps/`](apps/) | the eight apps, their state, and the programs that carry them |
| [`addons/`](addons/) | add-ons (none ported yet) |
| [`crates/`](crates/) | the shared code: engines, file readers and writers, the interface |
| [`tools/port/`](tools/port/) | building for SerenityOS: the target, the toolchain, the OS build, software OpenGL, the release script |
| [`packaging/serenity/`](packaging/serenity/) | the package, its installers and the SerenityOS port recipe |
| [`docs/`](docs/) | plans, gaps and progress; start with [`docs/gaps.md`](docs/gaps.md) |

State on 2026-12-11: version 0.14.0, meaning CadCraft carries chosen parts of the 0.14.0 release
([`docs/forward-port-0.14.0.md`](docs/forward-port-0.14.0.md)). Test packages have been built and run in guests; no
release has been published. What a release takes is in [`tools/port/RELEASE.md`](tools/port/RELEASE.md).

The same workspace also builds for Linux, Windows, macOS and the browser (WebAssembly + WebGPU). The tests and the
quality gate run there. Browser preview: https://rust.getcadcraft.com (unlisted).

Status of the Rust version as a whole: [ROADMAP.md](ROADMAP.md) and [docs/roadmap.md](docs/roadmap.md).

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
