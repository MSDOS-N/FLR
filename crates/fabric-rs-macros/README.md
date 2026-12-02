# `fabric-rs-macros`

[![crates.io](https://img.shields.io/crates/v/fabric-rs-macros.svg)](https://crates.io/crates/fabric-rs-macros)
[![docs.rs](https://docs.rs/fabric-rs-macros/badge.svg)](https://docs.rs/fabric-rs-macros)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](https://github.com/MSDOS-N/FLR/blob/main/LICENSE)

Procedural macros powering [**FLR v2**](https://github.com/MSDOS-N/FLR) (re-exported by [`fabric-rs-sdk`](https://crates.io/crates/fabric-rs-sdk)).

## Exported Macros

- **Entrypoints**: `#[mod_init]`, `#[client_init]`, `#[server_init]`, `#[pre_launch]`, `#[entrypoint("...")]`
- **Mixins**: `#[mixin(...)]` alongside `#[inject]`, `#[redirect]`, `#[modify_arg]`, `#[modify_variable]`, `#[modify_return_value]`, `#[wrap_operation]`, `#[accessor]`, and `#[invoker]`
- **JVM Subclasses**: `#[subclass(...)]` and `#[override_method(...)]`
- **Access Wideners**: `#[access_widener(...)]`
- **Compile-Time Bindings & IDs**: `bind_class!` (reads `.flr/sdk.flridx` or `FLR_SDK_INDEX`) and `id!`

Each macro emits native JNI `extern "system"` symbols, panic-safe shims via `fabric_rs::panic_guard`, and serialized `FLRMET02` metadata sections embedded in ELF (`.flr_meta`), PE (`.flrmeta`), or Mach-O (`__DATA,__flr_meta`).
