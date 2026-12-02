# Changelog

All notable changes to FLR v2 will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.3.0] - 2026-12-01

### Added
- **Full JVM Bytecode StackMap & Java 9+ GC `Cleaner` (`fabric-rs-codegen`)**:
  - Control-flow dataflow analyzer (`stack_map.rs`) generating valid `StackMapTable` frames across branches, loops, wide `Long`/`Double` slots, `TABLESWITCH`/`LOOKUPSWITCH`, and `try/catch` handlers (`java -Xverify:all`).
  - Support for `Float`/`Long`/`Double`/`MethodHandle`/`MethodType`/`Dynamic`/`InvokeDynamic`, `BootstrapMethods`, `Signature`, `InnerClasses`, `NestHost`, and `NestMembers`.
  - Automatic `java.lang.ref.Cleaner` + `LambdaMetafactory` closure reclamation in `NativeBridge`, plus Java 16+ `InvocationHandler.invokeDefault` forwarding for `default` interface methods.
- **Runtime Memory Safety, Version Fallbacks & Hot-Reload (`fabric-rs-sdk`)**:
  - `Borrowed<'borrow, 'local, T>` (`ctx.borrow::<T>(&obj)`) backed by `ManuallyDrop<T>` for panic/unwind-safe zero-copy borrowing, `ModRuntime` per-mod registry/cache, pinned `GlobalRef` class owners in `jni_cache`, and `active_closure_count()`.
  - `call_with_version_fallback` distinguishing missing class/member linkage errors from real runtime exceptions, `FLR_DEBUG=1` diagnostics, `mappings_stats()`, configurable `FLR_BFS_MAX_TYPES`, and `SdkMeta` binary protocol v3 validation.
  - Opt-in C-ABI `HotReloadSession` (`hot_reload.rs`) for swapping `cdylib` handlers in-process without restarting the JVM.
- **Expanded Minecraft & Fabric API Coverage (`fabric_rs::api`)**:
  - `ItemStorage`, `FluidStorage`, `BlockApiLookup`, `Storage`, `StorageView`, `LootTableEvents::modify` (`v2`/`v3`), and `ResourceLoader::register_reload_listener`.
  - `EntityTypeBuilder`, `MobCategory`, `Mob`, `PathfinderMob`, `GoalSelector`, `Goal`, and `EntityRendererRegistry`.
  - New `worldgen` module (`BiomeModifications`, `BiomeSelector`, `DecorationStep`).
  - `BlockColorRegistry` (`1.20.x–1.21.11` `ColorProviderRegistry` + `26.3+` `BlockTintsFactory`), `ParticleTypes`, `Level::add_particle`, `ServerLevel::send_particles`.
  - `MobEffect`, `MobEffectInstance`, `Potion`, `Enchantment`, `RecipeType`, `RecipeSerializer`, `LivingEntity::add_effect`.
  - Full `api::gui`: `Slot`, `AbstractContainerMenu`, `MenuProvider::simple`, `ServerPlayer::open_menu`, `Screen`, and `ScreenEvents::{before_init, after_init, before_render, after_render, remove}`.
  - Missing tick events (`ServerTickEvents::on_start_level_tick`, `ClientTickEvents::{on_start_tick, on_start_world_tick, on_end_world_tick}`), vanilla permission fallback in `Permissions::check`, and explicit `RenderHelpers` version guards + cross-version `fill_rect` / `draw_text`.
- **Strict Macro Validation & Typed Hooks (`fabric-rs-macros`)**:
  - Standalone marker macros (`#[inject]`, `#[override_method]`, etc.) emit `compile_error!` outside `#[mixin]` / `#[subclass]`.
  - Compile-time `.flridx` verification with Levenshtein `Did you mean` diagnostics (`FLR_STRICT_VALIDATE=1` / matching `mc_version`, plus `optional = true` / `validate = false`).
  - Typed hook arguments and return types alongside backwards-compatible `&[JObject]` slices.
- **CLI & Packaging Upgrades (`cargo-fabric`)**:
  - `cargo fabric watch [--server <dir>] [--hot-reload] [--once]`.
  - Automatic `-C target-feature=+crt-static` for `cargo-xwin` / `*-windows-msvc`, `aarch64-pc-windows-msvc` & `riscv64gc-unknown-linux-gnu` target support, `--fat-jar` skipped-targets `[WARNING]` summary, `SdkMeta` protocol compatibility check, and snapshot manifest resolution.

### Changed
- Default `source_fallback` changed from `"self-contained"` to `"none"` across `BuildConfig::default()` and `cargo fabric new` (now scaffolding `fabric-rs-sdk = "0.3"`).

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
