# Changelog

All notable changes to FLR v2 will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.2.1] - 2026-11-28

### Fixed

- Corrected GitHub repository URLs across `Cargo.toml`, `README.md`, `README.ru.md`, crate READMEs, and `docs/` from `MSDOS_N/FLR` to `MSDOS-N/FLR`.
- Updated `docs/publishing.md` `cargo publish` snippet to enforce sequential execution (`&& sleep 20`) and verified email reminder.

## [0.2.0] - 2026-11-28

### Added

- **Pure-Rust Compatibility Layer (`fabric-rs-sdk`, library crate `fabric_rs`)**:
  - Frame-scoped `JvmContext`, `McObject`, RAII `GlobalObject` / `GlobalHandle`, `FabricError`, and JNI FFI panic guards.
  - Ergonomic Fabric & Minecraft API wrappers under `fabric_rs::api`: registries (`Block`, `Item`, `BlockItem`, `BlockEntity`, `SoundEvent`), world & block states (`Level`, `ServerLevel`, `BlockPos`, `BlockState`, `ItemStack`, `ItemEntity`, `VoxelShape`), entities & players, NBT (`CompoundTag`, `ListTag`), Brigadier commands, Fabric lifecycle/tick/interaction events via dynamic JVM `Proxy` (`NativeBridge`), networking (`PayloadTypeRegistry`, `ServerPlayNetworking`, `ClientPlayNetworking`), creative tabs, block entity serialization (`ValueInput`, `ValueOutput`), data attachments/storage/permissions, and client rendering/model hooks.
  - Transparent version adaptation supporting both unobfuscated Minecraft `26.x+` and Intermediary-obfuscated `1.20.x–1.21.x` builds.
- **Procedural Macros (`fabric-rs-macros`)**:
  - Entrypoints: `#[mod_init]`, `#[client_init]`, `#[server_init]`, `#[pre_launch]`, `#[entrypoint("...")]`.
  - Mixins: `#[mixin]` with `#[inject]`, `#[redirect]`, `#[modify_arg]`, `#[modify_variable]`, `#[modify_return_value]`, `#[wrap_operation]`, `#[accessor]`, and `#[invoker]`.
  - Subclasses & Access Wideners: `#[subclass]`, `#[override_method]`, `#[access_widener]`.
  - Compile-time class binding (`bind_class!`) backed by `.flridx` indexes and `id!` resource identifier macro.
- **Pure-Rust Bytecode & Mapping Codegen (`fabric-rs-codegen`, `fabric-rs-core`)**:
  - `ClassWriter` / `CodeWriter` with automatic `StackMapTable` synthesis and `ClassReader` constant-pool relocator.
  - SDK JAR indexer (`.flridx`), Tiny v1/v2 & Mojmap parser/merger, Access Widener remapper, and `[package.metadata.fabric]` schema parser.
  - Per-mod namespace isolation (`dev/fabricrs/mod_<clean_id>/`) preventing bootstrap, loader, mixin, and subclass clashes across multiple Rust mods.
- **CLI Build Toolchain (`cargo-fabric`)**:
  - Commands: `sync`, `build`, `deploy`, `new`, `inspect`, `bindings`.
  - Binary metadata extraction (`FLRMET02` across ELF/PE/Mach-O sections), handler tree-shaking (only emitting `.class` stubs the mod actually uses), tree-shaken `FLRMAP02` runtime mappings, multi-platform cross-compilation (`cargo-xwin`, `cargo-zigbuild`, `cross`), embedded source fallback (`self-contained`, `thin`, `none`), and automatic `assets/<ns>/items/<stem>.json` synthesis for Minecraft `1.21.4+` / `26.3+`.
- **Showcase & Documentation**:
  - End-to-end showcase mod (`examples/showcase-mod`), MIT `LICENSE`, English & Russian READMEs, and full `docs/` manual.

### Changed

- Published crate package renamed from `fabric-rs` to `fabric-rs-sdk` (exposing `[lib] name = "fabric_rs"`) due to an existing unrelated crate on `crates.io`.
