# phone-os

A phone operating system that is **private by default**, has **Arabic built in**,
and is made of **small parts you can swap**. It runs on Linux and targets the
**SHIFTphone 8.1** first, with the **Fairphone 5** as a second phone (same chip).

It is built by Yaser together with AI agents. The plan is to make a great
everyday phone first, then grow it toward the full vision over time.

> Status: **phase 0, groundwork.** Nothing to install on a phone yet. Today you
> can build the code, run the tests, and (with Linux) build a virtual phone.

## What is here

| Folder | What it holds |
|---|---|
| `crates/roles` | The role model: which "slots" the system has (keyboard, lock screen, shell...) and how a component says it fills one |
| `crates/compd` | The component manager: picks which component fills each role, falls back to the default after 3 crashes, and can roll back |
| `crates/abupdate` | Safe updates: install into the spare copy of the system (A/B), try it, go back if it fails |
| `crates/hwprobe` | Hardware audit: reports what Linux sees on a phone (battery, modem, Wi-Fi, USB-C video...) |
| `crates/locale` | Arabic and right-to-left rules: text direction, Arabic or Western digits, Gulf defaults |
| `crates/shell` | Experiment: our future screen manager, built on Smithay. Today it runs in a window on a Linux desktop |
| `image/` | The recipe that builds a system image with Nura's tools (Nura was called postmarketOS) |
| `docs/` | Roadmap, architecture, design proposals (RFCs), the hardware test checklist, a glossary |

## Try it

You need [Rust](https://rustup.rs) and, for the shell experiment, the
`libxkbcommon` development package (`sudo apt install libxkbcommon-dev` on
Ubuntu). Then:

```sh
cargo test                     # run all unit tests
cargo run -p phoneos-hwprobe   # see what hardware this computer reports
tools/check.sh                 # run everything CI runs
cargo run -p phoneos-shell -- --command foot   # try the shell experiment in a window (needs a Wayland app such as foot)
```

Build and start the virtual phone (Linux only, about 10 GB of space, takes a while):

```sh
image/build.sh qemu-aarch64
image/run-qemu.sh
```

## Read next

- [Roadmap](docs/ROADMAP.md): the phases, and what "done" means for each
- [Architecture](docs/ARCHITECTURE.md): the parts and how they talk
- [Contributing](CONTRIBUTING.md): how changes get in (for people and AI agents)
- [Phase-0 hardware checklist](docs/hardware/phase0-checklist.md): what to test the day a phone arrives
- [Glossary](docs/glossary.md): plain-language meanings of the technical words

## Licence

Our code is under either the [MIT](LICENSE-MIT) or [Apache 2.0](LICENSE-APACHE)
licence, at your choice. Kernel patches follow the kernel's licence (GPL-2.0).
