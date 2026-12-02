<div align="center">

# FLR v2 (`fabric-rs-sdk` + `cargo-fabric`)

**Write universal Minecraft Fabric mods in Rust — with zero Gradle boilerplate, pure-Rust JVM bytecode generation, and automatic Intermediary / Mojmap adaptation.**

[![CI](https://github.com/MSDOS-N/FLR/actions/workflows/ci.yml/badge.svg)](https://github.com/MSDOS-N/FLR/actions/workflows/ci.yml)
[![crates.io: fabric-rs-sdk](https://img.shields.io/crates/v/fabric-rs-sdk.svg?label=fabric-rs-sdk)](https://crates.io/crates/fabric-rs-sdk)
[![crates.io: cargo-fabric](https://img.shields.io/crates/v/cargo-fabric.svg?label=cargo-fabric)](https://crates.io/crates/cargo-fabric)
[![docs.rs](https://docs.rs/fabric-rs-sdk/badge.svg)](https://docs.rs/fabric-rs-sdk)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

English | [Русский (README.ru.md)](README.ru.md)

</div>

---

## Overview

**FLR v2** is a complete compatibility layer and build toolchain for authoring Minecraft Fabric mods directly in **Rust** (`edition = "2024"`).

Instead of asking mod developers to maintain Java wrapper projects, Gradle toolchains, or bloated reflection bridges, FLR v2 derives mod metadata directly from `Cargo.toml`, compiles your Rust crate into native `cdylib` binaries (`.so` / `.dll` / `.dylib`), inspects embedded `FLRMET02` linker sections, and **synthesizes only the exact minimal `.class` handlers required by your mod** using a pure-Rust JVM classfile writer with full `StackMapTable` generation.

It supports **any Minecraft & Fabric version**:
- **Unobfuscated Minecraft (`26.x+`)** — indexes official runtime class descriptors directly and emits Java 21 bytecode compatible with modern JVMs (Java 21/25).
- **Obfuscated Minecraft (`1.20.x–1.21.x`)** — automatically parses Mojmap + Fabric Intermediary mappings, synthesizes Mixin refmaps (`<mod_id>.refmap.json`), remaps Access Wideners, and bundles **tree-shaken zlib-compressed mappings (`fabric_rs_mappings.bin`)** trimmed strictly to classes referenced by your binary.

---

## Architecture

```mermaid
flowchart LR
    Cargo["Cargo.toml + Rust src/"] -->|"#[mod_init], #[mixin], #[subclass], bind_class!"| Macros["fabric-rs-macros"]
    SDK["MC + Fabric JARs / Mappings"] -->|"cargo fabric sync"| Index[".flr/sdk.flridx"]
    Index -->|"compile-time check & codegen"| Macros
    Macros -->|"compiles cdylib + FLRMET02 sections"| Native["Native .so / .dll / .dylib"]
    Native -->|"tree_shaker + jvm_writer"| Jar["target/fabric/<mod>-<ver>.jar"]

    subgraph JarContents["Packaged Mod JAR"]
        J1["dev/fabricrs/mod_<id>/FlrLoader.class & RustBootstrap.class"]
        J2["Optional: NativeBridge / Mixin / Subclass .class"]
        J3["fabric.mod.json (+ mixins.json / refmap / accesswidener)"]
        J4["META-INF/natives/<os>-<arch>/*"]
        J5["Optional: META-INF/flr-src/ (source fallback)"]
    end
```

Every mod runs inside an isolated JVM package (`dev/fabricrs/mod_<clean_id>/`), so multiple FLR v2 mods never collide on loaders, bridges, mixins, or custom subclasses. By default (`source_fallback = "none"`), JARs bundle precompiled natives via `--fat-jar` for a tiny player-facing package; optional `"thin"` or `"self-contained"` modes enable `FlrRuntimeLoader` to unpack `/META-INF/flr-src/`, invoke local `cargo build --release`, cache the compiled library under `.fabric-rs/cache/<mod_id>/<hash>/`, and load it transparently.

---

## Key Features

- **Zero Gradle Workflow**: Author, sync, build, cross-compile, inspect, and deploy mods solely with `cargo fabric`.
- **`Cargo.toml`-Native Mod Manifest**: Configure `fabric.mod.json`, dependencies, target MC/Fabric versions, cross targets, and `source_fallback` modes under `[package.metadata.fabric]`.
- **Rich Fabric & Minecraft API**: Safe, frame-scoped `JvmContext`, `GlobalObject` / `GlobalHandle`, registries (`Block`, `Item`, `BlockEntity`, `SoundEvent`, creative tabs), `BlockState`, `ItemStack`, `Level` / `ServerLevel`, `CompoundTag` / `ListTag` NBT, Brigadier commands, lifecycle/tick/world events via dynamic JVM `Proxy`, C2S/S2C networking, attachments/storage/permissions, and client rendering/model hooks.
- **Full Java Subclassing & Mixins in Rust**:
  - `#[subclass(extends = "...", ...)]` + `#[override_method]` + `super_methods` for genuine JVM subclasses (e.g., custom `Block`, `BlockEntity`, `Item`, `Menu`, `BlockEntityRenderer`) without writing Java.
  - `#[mixin(target = "...", ...)]` supporting `@Inject` (`#[inject]`), `#[redirect]`, `#[modify_arg]`, `#[modify_variable]`, `#[modify_return_value]`, `#[wrap_operation]`, `#[accessor]`, and `#[invoker]`.
  - `#[access_widener]` annotations and file-based Access Wideners with automatic namespace translation.
- **`bind_class!` Compile-Time Codegen**: Generate checked Rust bindings for any indexed vanilla, Fabric API, or third-party mod Java class straight from `.flridx`.
- **Automatic Item Model Definitions**: Automatically generates `assets/<ns>/items/<stem>.json` wrappers for `assets/<ns>/models/item/<stem>.json` when packaging for Minecraft `1.21.4+` / `26.3+`.

---

## Workspace Crates

| Crate | Package Name (`crates.io`) | Rust Lib Name | Purpose |
| :--- | :--- | :--- | :--- |
| [`crates/fabric-rs`](crates/fabric-rs) | [`fabric-rs-sdk`](https://crates.io/crates/fabric-rs-sdk) | `fabric_rs` | Public modding SDK (`JvmContext`, `GlobalObject`, events, API wrappers, panic guards, re-exported macros) |
| [`crates/cargo-fabric`](crates/cargo-fabric) | [`cargo-fabric`](https://crates.io/crates/cargo-fabric) | CLI binary | `cargo fabric` subcommand (`sync`, `build`, `deploy`, `new`, `inspect`, `bindings`) |
| [`crates/fabric-rs-macros`](crates/fabric-rs-macros) | [`fabric-rs-macros`](https://crates.io/crates/fabric-rs-macros) | `fabric_rs_macros` | Proc-macros for entrypoints, mixins, subclasses, access wideners, `bind_class!`, and `id!` |
| [`crates/fabric-rs-codegen`](crates/fabric-rs-codegen) | [`fabric-rs-codegen`](https://crates.io/crates/fabric-rs-codegen) | `fabric_rs_codegen` | Pure-Rust JVM `.class` writer (`StackMapTable`), JAR SDK indexer, Rust emitter, and bytecode generators |
| [`crates/fabric-rs-core`](crates/fabric-rs-core) | [`fabric-rs-core`](https://crates.io/crates/fabric-rs-core) | `fabric_rs_core` | Descriptors, Tiny v1/v2 & Mojmap parsers, Access Widener remapper, manifest schema, and `FLRMET02` metadata |

> **Package vs. Library Name Note:** Because the name `fabric-rs` was already taken on `crates.io` by an unrelated project, the SDK crate is published as **`fabric-rs-sdk`** with `[lib] name = "fabric_rs"`. Add `fabric-rs-sdk = "0.3"` in `Cargo.toml` and write `use fabric_rs::prelude::*;` in Rust.

---

## Quick Start

### 1. Install `cargo-fabric`

From `crates.io`:

```bash
cargo install cargo-fabric
```

Or from a local clone:

```bash
git clone https://github.com/MSDOS-N/FLR.git
cd FLR
cargo install --path crates/cargo-fabric
```

*(Requires Rust stable and JDK 21+ — use JDK 25 when running Minecraft `26.3+` locally.)*

### 2. Create a Mod Project

```bash
cargo fabric new my-mod --id my_mod --mc 26.3
cd my-mod
```

Your generated `Cargo.toml` defines both Cargo and Fabric metadata:

```toml
[package]
name = "my-mod"
version = "0.1.0"
edition = "2024"

[lib]
crate-type = ["cdylib"]

[dependencies]
fabric-rs-sdk = "0.3"

[package.metadata.fabric]
id = "my_mod"
name = "My Rust Mod"
environment = "*"

[package.metadata.fabric.toolchain]
mc_version = "26.3"

[package.metadata.fabric.build]
source_fallback = "none"
```

### 3. Write Rust Mod Logic (`src/lib.rs`)

```rust
use fabric_rs::prelude::*;

bind_class!("net.minecraft.SharedConstants" as McSharedConstants);

#[subclass(
    extends = "net.minecraft.world.level.block.Block",
    name = "RustReactorBlock",
    constructors = ["(Lnet/minecraft/world/level/block/state/BlockBehaviour$Properties;)V"],
    has_handle = false
)]
pub mod rust_reactor_block {
    use super::*;

    #[override_method(
        name = "useWithoutItem",
        desc = "(Lnet/minecraft/world/level/block/state/BlockState;Lnet/minecraft/world/level/Level;Lnet/minecraft/core/BlockPos;Lnet/minecraft/world/entity/player/Player;Lnet/minecraft/world/phys/BlockHitResult;)Lnet/minecraft/world/InteractionResult;"
    )]
    pub fn on_use<'local>(
        ctx: &mut JvmContext<'local>,
        _this: fabric_rs::jni::objects::JObject<'local>,
        args: &[fabric_rs::jni::objects::JObject<'local>],
    ) -> Result<fabric_rs::jni::objects::JObject<'local>, FabricError> {
        let level = Level::from_jobject(unsafe { fabric_rs::jni::objects::JObject::from_raw(args[1].as_raw()) });
        let is_client = level.is_client_side(ctx)?;
        std::mem::forget(level);
        if !is_client {
            let player = Player::from_jobject(unsafe { fabric_rs::jni::objects::JObject::from_raw(args[3].as_raw()) });
            let _ = player.send_message(ctx, "[my_mod] Activated from Rust!");
            std::mem::forget(player);
        }
        InteractionResult::Success.to_java(ctx)
    }
}

#[mod_init]
pub fn on_init(ctx: &mut JvmContext<'_>) -> Result<(), FabricError> {
    let gem = Registry::register_item(
        ctx,
        &id!("my_mod", "rust_gem"),
        ItemProperties::new().stacks_to(64).rarity(Rarity::Rare),
    )?;
    let gem_global = ctx.persist(&gem)?;

    Registry::register_custom_block_with_item(
        ctx,
        &id!("my_mod", "rust_reactor"),
        rust_reactor_block::JAVA_CLASS,
        BlockProperties::new().strength(3.0, 6.0).requires_correct_tool(),
        ItemProperties::new().stacks_to(64),
    )?;

    CreativeModeTabEvents::modify_output(ctx, &CreativeTabs::building_blocks(), move |c, out| {
        let item: Item<'_> = gem_global.borrow(c)?;
        out.accept_item(c, &item)?;
        Ok(())
    })?;

    ServerLifecycleEvents::on_server_started(ctx, |c, server| {
        let ver = server.get_server_version(c)?;
        println!("[my_mod] Running on MC {}", ver);
        Ok(())
    })
}
```

### 4. Sync, Build, Inspect & Deploy

```bash
# Optional: pre-index Minecraft + Fabric API JARs (runs automatically on build)
cargo fabric sync

# Build release JAR for the host platform
cargo fabric build --release

# Inspect generated .class handlers, natives, source fallback, and fabric.mod.json
cargo fabric inspect target/fabric/my_mod-0.1.0.jar

# Deploy directly to a local Fabric server and/or Prism Launcher instance
cargo fabric deploy --server /path/to/fabric-server --prism 26.3
```

---

## Documentation

| Guide | Topics Covered |
| :--- | :--- |
| [Getting Started](docs/getting-started.md) | Prerequisites, CLI commands (`new`, `sync`, `build`, `watch`, `deploy`, `inspect`, `bindings`), and `showcase-mod` walkthrough |
| [Cargo Manifest Reference](docs/cargo-manifest.md) | Complete `[package.metadata.fabric]` schema, toolchain discovery, targets, Java version inference, and `fabric.mod.json` mapping |
| [Modding API Guide](docs/modding-api.md) | `JvmContext`, `GlobalObject`, entrypoints, registries, world/blocks/items/NBT, Brigadier commands, events, networking, data & client APIs |
| [Mixins, Subclasses & `bind_class!`](docs/mixins-and-subclasses.md) | Writing Mixins, typed hooks, compile-time `.flridx` validation, overriding JVM classes cleanly, Access Wideners, and `bind_class!` |
| [Cross-Compilation & Fallback](docs/cross-compilation.md) | Universal fat JARs, `cargo-xwin` static CRT for Windows MSVC, `cargo-zigbuild`, `riscv64`, `cross`, and runtime `source_fallback` |
| [Version Compatibility Matrix](docs/compatibility-matrix.md) | MC `1.20.1–26.3+` & snapshot mapping, `RenderHelpers` support, safe JNI `Borrowed`, and diagnostic env vars |
| [Architecture Internals](docs/architecture.md) | `FLRMET02` linker sections, pure-Rust `ClassWriter` + `StackMapTable`, `FLRMAP02` tree-shaken mappings, and loader isolation |
| [Publishing Guide](docs/publishing.md) | `crates.io` dependency release order, verification checklist, and GitHub release hygiene |

---

## Example Project

Check out [`examples/showcase-mod`](examples/showcase-mod) for a working mod demonstrating entrypoints (`#[mod_init]`, `#[server_init]`, `#[client_init]`), `bind_class!`, `#[subclass]`, `#[mixin]`, item/block registration, creative tab hooks, lifecycle/tick events, NBT serialization, and Brigadier `/flrtest` verification commands.

---

## Contributing & License

Contributions are welcome! See [CONTRIBUTING.md](CONTRIBUTING.md) for local testing instructions (including JVM bytecode verification tests) and [CHANGELOG.md](CHANGELOG.md) for release notes.

Licensed under the [MIT License](LICENSE). Copyright © 2026 MSDOS_N.
