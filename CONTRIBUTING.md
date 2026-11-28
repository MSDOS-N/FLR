# Contributing to FLR v2

Thank you for your interest in contributing to FLR v2 (`https://github.com/MSDOS-N/FLR`)!

## Workspace Layout

- [`crates/fabric-rs-core`](crates/fabric-rs-core) — Zero-JVM shared core: JVM descriptor parser, Tiny v1/v2 and Mojmap ProGuard mapping parsers, Access Widener parser/remapper, `Cargo.toml` (`[package.metadata.fabric]`) manifest schema, `.flridx` SDK index structs, and `FLRMET02` binary metadata records.
- [`crates/fabric-rs-codegen`](crates/fabric-rs-codegen) — Pure-Rust JVM `.class` writer (with `StackMapTable`), constant-pool relocator, JAR SDK indexer, Rust `bind_class!` emitter, and Mixin/Subclass/Bootstrap generators. Also contains Java loader sources in `java_src/` and precompiled Java 8 templates in `assets/`.
- [`crates/fabric-rs-macros`](crates/fabric-rs-macros) — Procedural macros (`#[mod_init]`, `#[mixin]`, `#[subclass]`, `#[access_widener]`, `bind_class!`, `id!`) emitting JNI trampolines and `FLRMET02` metadata sections.
- [`crates/fabric-rs`](crates/fabric-rs) — Package `fabric-rs-sdk` (`[lib] name = "fabric_rs"`): public modding runtime (`JvmContext`, `GlobalObject`), panic-safe JNI boundary helpers, dynamic runtime remapping, and Fabric/Minecraft API wrappers.
- [`crates/cargo-fabric`](crates/cargo-fabric) — `cargo-fabric` CLI toolchain (`sync`, `build`, `deploy`, `new`, `inspect`, `bindings`).
- [`examples/showcase-mod`](examples/showcase-mod) — Self-contained showcase Fabric mod exercising entrypoints, custom items, custom block subclasses, mixins, `bind_class!`, events, NBT, and Brigadier commands.

## Prerequisites

- **Rust toolchain**: `stable` (edition `2024`) via [rustup](https://rustup.rs/).
- **JDK 21 or newer** (`javac`, `java`, `javap` on `PATH`): required by the bytecode verification test suite (`synthesized_classfiles_pass_jvm_bytecode_verifier` in `fabric-rs-codegen`), and JDK 25 when running Minecraft `26.3+` servers locally.
- **Optional cross-compilation tools**: `cargo-xwin`, `cargo-zigbuild` + `zig`, or `cross`.

## Running Tests & Checks

Run all unit, integration, JVM verification, and doc tests across the workspace:

```bash
cargo test --workspace
```

Verify documentation builds with zero warnings (`docs.rs` readiness):

```bash
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps
```

Build the CLI and test packaging `examples/showcase-mod`:

```bash
cargo build --release -p cargo-fabric
./target/release/cargo-fabric build --release --manifest-path examples/showcase-mod/Cargo.toml
./target/release/cargo-fabric inspect examples/showcase-mod/target/fabric/showcase_mod-0.2.0.jar
```

> **Note:** When testing `showcase-mod` against a local Fabric server or Prism Launcher instance, remember that `Test_server/` and `.fabric/` are gitignored and should never be committed.

## Modifying `FlrRuntimeLoader.java` or `FlrThinLoader.java`

If you edit Java loader sources under `crates/fabric-rs-codegen/java_src/dev/fabricrs/loader/`, recompile them with `--release 8` targeting `crates/fabric-rs-codegen/assets/` so every generated mod JAR keeps Java 8 loader compatibility:

```bash
javac --release 8 -d crates/fabric-rs-codegen/assets \
  crates/fabric-rs-codegen/java_src/dev/fabricrs/loader/*.java
```

## Coding Guidelines

1. Keep `fabric-rs-core` and `fabric-rs-codegen` strictly pure Rust without runtime JVM linking dependencies.
2. Wrap all cross-FFI Rust entrypoints and trampolines with `panic_guard` so Rust panics never unwind across JNI boundaries.
3. Cache JNI class/field/method lookups or use dynamic mappings (`mappings.rs`) when targeting Minecraft classes that differ between Intermediary (`<= 1.21.11`) and unobfuscated (`26.x+`) versions.
4. Add/update docstrings (`///`), tests, and relevant files in `docs/` when adding APIs or CLI flags.
5. Do not commit game assets, JARs, server worlds, or `.zip` archives.
