# Getting Started with FLR v2

This guide walks through setting up FLR v2, scaffolding your first Minecraft Fabric mod in Rust, indexing target Minecraft/Fabric JARs, building a runnable `.jar`, and inspecting or deploying it.

---

## Prerequisites

1. **Rust toolchain (`stable`, edition `2024`)**:
   Install via [rustup](https://rustup.rs/).
2. **Java Development Kit (JDK)**:
   - JDK **21+** is required for general development and bytecode verification tests.
   - JDK **25+** is required when running Minecraft **`26.3+`** clients or servers locally.
   - Ensure `java` (and `javac` / `javap` if running workspace tests) is on your `PATH`.
3. **`curl`** (Linux/macOS/Windows):
   Used by `cargo fabric sync` if it needs to fetch Minecraft JARs or Fabric mappings from Mojang Piston-Meta and Fabric Maven.
4. **Optional cross-compilation tools**:
   See the [Cross-Compilation & Source Fallback](cross-compilation.md) guide for `cargo-xwin`, `cargo-zigbuild`, and `cross`.

---

## Installing `cargo-fabric`

Install from crates.io:

```bash
cargo install cargo-fabric
```

Or build from a local clone of `https://github.com/MSDOS-N/FLR`:

```bash
git clone https://github.com/MSDOS-N/FLR.git
cd FLR
cargo install --path crates/cargo-fabric
```

Verify installation:

```bash
cargo fabric help
```

---

## Creating a New Mod Project

Scaffold a standalone project using `cargo fabric new`:

```bash
cargo fabric new my-rust-mod --id my_rust_mod --mc 26.3
cd my-rust-mod
```

Supported flags for `cargo fabric new`:

| Flag | Description | Default |
| :--- | :--- | :--- |
| `<dir>` | Target project directory | *(required)* |
| `--id <mod_id>` | Fabric mod ID (sets `package.metadata.fabric.id` and crate name) | Directory basename (`-` → `_`) |
| `--mc <version>` | Target Minecraft version (`toolchain.mc_version`) | `26.3` |
| `--fabric-rs-path <path>` / `--sdk-path <path>` | Path to a local clone of `crates/fabric-rs` (otherwise uses `"0.3"` from crates.io) | crates.io `fabric-rs-sdk = "0.3"` |

Generated layout:

```text
my-rust-mod/
├── Cargo.toml   # Contains [dependencies] fabric-rs-sdk + [package.metadata.fabric]
└── src/
    └── lib.rs   # #[mod_init] starter entrypoint using fabric_rs::prelude::*
```

> **Note on package vs. library name:** Because `fabric-rs` was already taken on crates.io, your `Cargo.toml` specifies `fabric-rs-sdk = "0.3"`, while all Rust imports inside `src/` continue to use `use fabric_rs::prelude::*;`.

---

## Indexing the Target SDK (`cargo fabric sync`)

Before building (or if you use `bind_class!` in your IDE with `rust-analyzer`), sync the SDK index:

```bash
cargo fabric sync
```

Optional overrides:
- `--manifest-path <Cargo.toml>` — target a non-CWD manifest.
- `--server <path>` — prioritize JARs under a Fabric server directory.
- `--prism <instance_name>` — inspect a Prism Launcher instance under `~/.local/share/PrismLauncher/instances/<name>/minecraft/`.
- `--force` — force re-indexing even when `~/.cache/flr/index/mc_<ver>.flridx` already exists.

Where `cargo fabric sync` looks for JARs automatically:
1. Explicit overrides in `[package.metadata.fabric.toolchain]` (`mc_jar`, `fabric_api_jar`, `fabric_loader_jar`).
2. `--server` path, current/parent directories, and `Test_server/` / `test_server/` (`versions/<mc>/server-<mc>.jar`, `.fabric/server/<mc>-server.jar`, `mods/fabric-api-*.jar`, `libraries/net/fabricmc/fabric-loader/`, `libraries/com/mojang/brigadier-*`).
3. Prism Launcher instances and libraries under `$HOME/.local/share/PrismLauncher`.
4. Automatic download from Mojang `version_manifest_v2.json` and `maven.fabricmc.net` into `~/.cache/flr/`.

The resulting index is stored at both `~/.cache/flr/index/mc_<mc>.flridx` and `.flr/sdk.flridx`.

---

## Building the Mod JAR (`cargo fabric build`)

Compile native `cdylib` target(s) and package the Fabric `.jar`:

```bash
cargo fabric build --release
```

Default output path: `target/fabric/<clean_id>-<version>.jar`.

Useful flags:

| Flag | Effect |
| :--- | :--- |
| `--release` | Compiles Cargo in `--release` mode (recommended for distribution) |
| `--target <triple>` | Compiles a specific Rust target triple (repeatable for multi-OS universal JARs) |
| `--fat-jar` | Compiles all targets listed under `[package.metadata.fabric.build].targets` |
| `--strict-targets` | Fails instead of skipping missing cross-toolchains |
| `--output <path>` / `-o <path>` | Overrides the output `.jar` path |
| `--no-source-fallback` | Omits `META-INF/flr-src/` regardless of `Cargo.toml` setting |
| `--manifest-path`, `--server`, `--prism` | Manifest / SDK discovery overrides |

---

## Inspecting, Generating Bindings, and Deploying

### Inspecting the Built JAR

Verify which `.class` handlers, natives, mappings, `fabric.mod.json`, and source fallback were bundled:

```bash
cargo fabric inspect target/fabric/my_rust_mod-0.1.0.jar
```

### Emitting Inspectable Bindings for Any Java Class

Preview the exact Rust struct & method wrappers that `bind_class!` expands for any class in `.flr/sdk.flridx`:

```bash
cargo fabric bindings --class net.minecraft.SharedConstants
cargo fabric bindings --class net.minecraft.world.level.block.Block --out src/gen_block.rs
```

### Deploying or Watching During Development (`deploy` / `watch`)

```bash
cargo fabric deploy --server /path/to/Test_server --prism 26.3
cargo fabric watch --server /path/to/Test_server --hot-reload
```

- `deploy` copies the built `.jar` (or `--jar <custom.jar>`) into `<server>/mods/` and/or `~/.local/share/PrismLauncher/instances/<name>/minecraft/mods/`.
- `watch` monitors `src/`, `assets/`, `data/`, and `Cargo.toml`, automatically rebuilding/packaging and staging updated JARs (or hot-reload `cdylib` artifacts under `<server>/config/<mod_id>/hot_reload/` when `--hot-reload` is passed; pass `--once` for CI).

---

## Studying `examples/showcase-mod`

Explore [`examples/showcase-mod/src/lib.rs`](../examples/showcase-mod/src/lib.rs) in this repository for a full reference implementation covering:
- `#[mod_init]`, `#[server_init]`, and `#[client_init]` entrypoints
- `bind_class!("net.minecraft.SharedConstants" as McSharedConstants)`
- Custom `#[subclass]` block (`RustReactorBlock` extending `Block` and overriding `useWithoutItem`)
- Custom `#[mixin]` hooking `LivingEntity::jumpFromGround()V`
- Item & custom block registration + `CreativeModeTabEvents::modify_output`
- Server lifecycle, tick, connection events, and Brigadier commands (`/flrtest ping`, `/flrtest bindcheck`, `/flrtest all`)
