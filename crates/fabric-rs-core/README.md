# `fabric-rs-core`

[![crates.io](https://img.shields.io/crates/v/fabric-rs-core.svg)](https://crates.io/crates/fabric-rs-core)
[![docs.rs](https://docs.rs/fabric-rs-core/badge.svg)](https://docs.rs/fabric-rs-core)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](https://github.com/MSDOS-N/FLR/blob/main/LICENSE)

Zero-JVM shared core crate for [**FLR v2**](https://github.com/MSDOS-N/FLR), providing:

- **`manifest`**: Parser and serde schemas for `[package.metadata.fabric]` in `Cargo.toml` (`FabricManifest`, `ToolchainConfig`, `BuildConfig`, `SourceFallbackMode`) plus `fabric.mod.json` and `*.mixins.json` emitters.
- **`metadata`**: `FLRMET02` linker metadata records (`EntrypointMeta`, `MixinMeta`, `SubclassMeta`, `AccessWidenerRule`) and JNI mangling (`jni_symbol_name`, `jni_mangle_segment`).
- **`descriptor`**: JVM field/method descriptor parser and remapper (`JvmType`, `MethodDescriptor`, `remap_descriptor`).
- **`tiny` & `mojmap`**: Streaming parsers for Tiny v1/v2 (`intermediary`) and Mojang ProGuard mappings (`MappingMerger`).
- **`access_widener`**: Access Widener parser and `named` → `intermediary` remapper.
- **`index`**: Compressed `.flridx` SDK index representation (`SdkIndex`, `ClassEntry`, `MethodEntry`, `FieldEntry`).

Intended primarily as a shared foundation for `fabric-rs-sdk`, `fabric-rs-codegen`, `fabric-rs-macros`, and `cargo-fabric`.
