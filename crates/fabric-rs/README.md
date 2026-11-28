# `fabric-rs-sdk` (`use fabric_rs::...`)

[![crates.io](https://img.shields.io/crates/v/fabric-rs-sdk.svg)](https://crates.io/crates/fabric-rs-sdk)
[![docs.rs](https://docs.rs/fabric-rs-sdk/badge.svg)](https://docs.rs/fabric-rs-sdk)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](https://github.com/MSDOS-N/FLR/blob/main/LICENSE)

Public Rust modding SDK for Minecraft **Fabric Loader** and **Fabric API** as part of [**FLR v2**](https://github.com/MSDOS-N/FLR).

> **Package vs. Library Name:** Published on `crates.io` as `fabric-rs-sdk` (because `fabric-rs` was already taken), while exposing `[lib] name = "fabric_rs"`. Add `fabric-rs-sdk = "0.2"` in `Cargo.toml` and write `use fabric_rs::prelude::*;` in Rust.

## Features

- **Safe JNI Runtime (`JvmContext`, `GlobalObject`, `McObject`)**: Frame-scoped JNI access, automatic cached class/field/method lookup (`jni_cache`), and `panic_guard` FFI unwinding protection.
- **Version-Adaptive Bindings (`fabric_rs::api`)**:
  - `base`: `Identifier` (`Identifier` on `26.x+`, `ResourceLocation` on `<= 1.21.11`), `Component`, `ResourceKey`, `TagKey`
  - `registry` & `item_group`: `BuiltInRegistries`, `Registry`, `Block`, `Item`, `BlockItem`, `SoundEvent`, `CreativeModeTabEvents`
  - `world`, `nbt`, `block_entity`, `entity`: `BlockPos`, `BlockState`, `ItemStack`, `Level`, `ServerLevel`, `CompoundTag`, `ListTag`, `FabricBlockEntityTypeBuilder`, `ValueInput`, `ValueOutput`, `Player`, `ServerPlayer`
  - `event`, `command`, `network`, `gui`, `data`, `client`, `server`: Fabric lifecycle/tick/interaction callbacks via `NativeBridge`, Brigadier command builders, C2S/S2C networking, attachments/permissions, client rendering & model helpers
- **Re-exported Proc-Macros (`fabric-rs-macros`)**: `#[mod_init]`, `#[client_init]`, `#[server_init]`, `#[pre_launch]`, `#[mixin]`, `#[subclass]`, `#[access_widener]`, `bind_class!`, `id!`.

## Usage

```toml
[lib]
crate-type = ["cdylib"]

[dependencies]
fabric-rs-sdk = "0.2"

[package.metadata.fabric]
id = "my_mod"
mc_version = "26.3"
```

```rust,no_run
use fabric_rs::prelude::*;

#[mod_init]
pub fn on_init(ctx: &mut JvmContext<'_>) -> Result<(), FabricError> {
    println!("Initialized on Minecraft {}", ctx.mc_version());
    Registry::register_item(
        ctx,
        &id!("my_mod", "rust_gem"),
        ItemProperties::new().stacks_to(64).rarity(Rarity::Rare),
    )?;
    Ok(())
}
```

Build and package with [`cargo-fabric`](https://crates.io/crates/cargo-fabric):

```bash
cargo install cargo-fabric
cargo fabric build --release
```

See the [FLR v2 Documentation](https://github.com/MSDOS-N/FLR/tree/main/docs) for full guides on Mixins, JVM subclasses, `bind_class!`, and cross-compilation.
