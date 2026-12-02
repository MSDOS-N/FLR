# `cargo-fabric`

[![crates.io](https://img.shields.io/crates/v/cargo-fabric.svg)](https://crates.io/crates/cargo-fabric)
[![docs.rs](https://docs.rs/cargo-fabric/badge.svg)](https://docs.rs/cargo-fabric)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](https://github.com/MSDOS-N/FLR/blob/main/LICENSE)

Universal Cargo build, SDK indexing, cross-compilation, and `.jar` packaging CLI for [**FLR v2**](https://github.com/MSDOS-N/FLR).

## Installation

```bash
cargo install cargo-fabric
```

## Subcommands

| Command | Description |
| :--- | :--- |
| `cargo fabric new <dir> [--id <mod_id>] [--mc <ver>]` | Scaffold a standalone Rust Fabric mod project using `fabric-rs-sdk` |
| `cargo fabric sync [--server <dir>] [--prism <inst>] [--force]` | Index Minecraft, Fabric Loader, Fabric API JARs & mappings into `.flr/sdk.flridx` |
| `cargo fabric build [--release] [--target <triple>] [--fat-jar]` | Compile `cdylib` target(s), tree-shake `FLRMET02` handlers, emit `.class` stubs, and package a Fabric `.jar` |
| `cargo fabric deploy [--server <dir>] [--prism <inst>]` | Copy built `.jar` to a Fabric server or Prism Launcher instance |
| `cargo fabric inspect <mod.jar>` | Inspect generated `.class` handlers, bundled natives, embedded source fallback, and `fabric.mod.json` |
| `cargo fabric bindings --class <java.class.Name>` | Emit inspectable Rust bindings from `.flr/sdk.flridx` |

See the [Getting Started](https://github.com/MSDOS-N/FLR/blob/main/docs/getting-started.md) and [Cross-Compilation](https://github.com/MSDOS-N/FLR/blob/main/docs/cross-compilation.md) guides for full workflows.
