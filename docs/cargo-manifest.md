# Cargo Manifest Reference (`[package.metadata.fabric]`)

FLR v2 replaces `fabric.mod.json`, `gradle.properties`, `build.gradle`, and `*.mixins.json` authoring with declarative TOML sections inside your crate's `Cargo.toml`.

---

## Minimal Complete Example

```toml
[package]
name = "example-mod"
version = "1.0.0"
edition = "2024"
license = "MIT"
description = "An example Fabric mod written in Rust"
authors = ["YourName"]

[lib]
crate-type = ["cdylib"]

[dependencies]
fabric-rs-sdk = "0.3"

[package.metadata.fabric]
id = "example_mod"
name = "Example Rust Mod"
environment = "*"
icon = "assets/example_mod/icon.png"

[package.metadata.fabric.contact]
homepage = "https://example.com"
sources = "https://github.com/you/example-mod"
issues = "https://github.com/you/example-mod/issues"

[package.metadata.fabric.depends]
fabricloader = ">=0.16.0"
minecraft = "~26.3"
fabric-api = "*"

[package.metadata.fabric.toolchain]
mc_version = "26.3"
fabric_loader = "0.20.1"
fabric_api = "0.167.0+26.3"

[package.metadata.fabric.build]
targets = ["x86_64-unknown-linux-gnu", "x86_64-pc-windows-gnu"]
strict_targets = false
source_fallback = "none"
```

> **Required `[lib]` setting:** Always declare `crate-type = ["cdylib"]` so Cargo compiles a dynamic shared library (`.so`, `.dll`, or `.dylib`) instead of only an `.rlib`.

---

## `[package.metadata.fabric]`

Fields fallback to standard `[package]` metadata when omitted (`name`, `version`, `description`, `license`, `authors`).

| Key | Type | Default | Description |
| :--- | :--- | :--- | :--- |
| `id` | `String` | `[package].name` (`-` → `_`) | Fabric mod ID; sanitized via `clean_id()` (`[a-z0-9_]`) for generated JVM package names `dev/fabricrs/mod_<clean_id>/` and JAR output filenames |
| `name` | `Option<String>` | `[package].name` | Human-readable display name in `fabric.mod.json` |
| `version` | `Option<String>` | `[package].version` | Mod version written to `fabric.mod.json` |
| `description` | `Option<String>` | `[package].description` | Mod description |
| `authors` | `Vec<String>` | `[package].authors` | Author list |
| `contributors` | `Vec<String>` | `[]` | Contributor list |
| `license` | `Option<String>` | `[package].license` | SPDX license identifier |
| `icon` | `Option<String>` | `None` | Path inside `assets/` to the mod icon (e.g. `"assets/my_mod/icon.png"`) |
| `environment` | `String` | `"*"` | Fabric loader environment filter: `"*"`, `"client"`, or `"server"` |
| `access_widener` | `Option<String>` | `None` | Relative path to an external `.accesswidener` file (merged with `#[access_widener]` rules if both exist) |

### Dependency Tables

Emitted directly into `fabric.mod.json`:
- `[package.metadata.fabric.depends]` — Hard requirements. If `fabricloader` or `minecraft` are omitted, `FabricManifest` defaults them to `">=0.16.0"` and `"~<toolchain.mc_version>"`.
- `[package.metadata.fabric.recommends]`
- `[package.metadata.fabric.suggests]`
- `[package.metadata.fabric.breaks]`
- `[package.metadata.fabric.conflicts]`
- `[package.metadata.fabric.custom]` — Arbitrary JSON values forwarded under `"custom"` in `fabric.mod.json`.
- `[package.metadata.fabric.contact]` — Supports `homepage`, `sources`, `issues`, and `email`.

---

## `[package.metadata.fabric.toolchain]`

Controls which Minecraft, Fabric Loader, Fabric API, and mappings artifacts `cargo fabric sync` / `build` index:

| Key | Type | Default | Description |
| :--- | :--- | :--- | :--- |
| `mc_version` | `String` | `"26.3"` | Target Minecraft version (controls Piston-Meta downloads, mappings selection, and default Java classfile version) |
| `fabric_loader` | `Option<String>` | `None` (downloads `"0.20.1"` if needed) | Target Fabric Loader version |
| `fabric_api` | `Option<String>` | `None` (`"*"` metadata label) | Target Fabric API version |
| `mc_jar` | `Option<String>` | Auto-discovered | Explicit local path to Minecraft client/server JAR |
| `fabric_api_jar` | `Option<String>` | Auto-discovered | Explicit local path to Fabric API JAR |
| `fabric_loader_jar` | `Option<String>` | Auto-discovered | Explicit local path to Fabric Loader JAR |
| `mappings` | `Option<String>` | Auto-fetched for `<= 1.21.11` | Optional mappings override path |

---

## `[package.metadata.fabric.build]`

Controls compilation targets, Java bytecode version, JAR path, and embedded source fallback:

| Key | Type | Default | Description |
| :--- | :--- | :--- | :--- |
| `targets` | `Vec<String>` | 5 common triples (below) | Target triples used when `--fat-jar` is passed |
| `strict_targets` | `bool` | `false` | If `true`, fail build if any foreign cross-toolchain is missing (non-strict `--fat-jar` prints a `[WARNING]` summary of skipped targets) |
| `source_fallback` | `SourceFallbackMode` | `"none"` | `"none"`, `"thin"`, or `"self-contained"` |
| `java_version` | `Option<u16>` | Inferred from `mc_version` | Classfile target Java version (`8`, `16`, `17`, `21`) |
| `output_jar` | `Option<String>` | `target/fabric/<clean_id>-<ver>.jar` | Custom JAR output path (relative to `Cargo.toml` or absolute) |
| `vendor_sources` | `bool` | `false` | Reserved source vendoring toggle |

Default `--fat-jar` target list (`BuildConfig::default()`):
- `x86_64-unknown-linux-gnu`
- `aarch64-unknown-linux-gnu`
- `riscv64gc-unknown-linux-gnu`
- `x86_64-pc-windows-gnu`
- `aarch64-pc-windows-msvc`
- `x86_64-apple-darwin`
- `aarch64-apple-darwin`

*(You can also compile specific triples explicitly via `--target x86_64-pc-windows-msvc`, etc.)*

### Automatic `java_version` Selection

If `[package.metadata.fabric.build].java_version` is omitted, `FabricManifest::target_java_version()` selects:
- `21` (classfile major `65`) for Minecraft `26.x+`, `1.21.x`, `1.20.5`, and `1.20.6` (Java 21 bytecode executes cleanly on JDK 21 and JDK 25 while matching Mixin `JAVA_21`)
- `17` for `1.18`–`1.20.4`
- `16` for `1.17`
- `8` for older versions

---

## `[package.metadata.fabric.bindings]`

```toml
[package.metadata.fabric.bindings]
packages = ["net.minecraft.world.level"]
classes = ["net.minecraft.SharedConstants"]
```

Optional configuration schema for tracking SDK packages/classes alongside inline `bind_class!` invocations.

---

## Automatic Resource Processing

During JAR packaging, `cargo-fabric` automatically bundles:
- `assets/` → `assets/` inside the `.jar`
- `data/` → `data/` inside the `.jar`
- **Automatic item model definitions (`1.21.4+` / `26.3+`)**: For every `assets/<ns>/models/item/<stem>.json`, if `assets/<ns>/items/<stem>.json` does not already exist on disk, `cargo-fabric` emits it automatically:
  ```json
  {
    "model": {
      "type": "minecraft:model",
      "model": "<ns>:item/<stem>"
    }
  }
  ```
