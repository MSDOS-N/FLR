# Cross-Compilation & Embedded Source Fallback

FLR v2 mod JARs can ship precompiled native libraries for multiple operating systems and CPU architectures (`linux-x86_64`, `linux-aarch64`, `windows-x86_64`, `macos-x86_64`, `macos-aarch64`, etc.) inside `META-INF/natives/<platform>/` — and optionally embed standalone Rust sources under `META-INF/flr-src/` as a zero-binary fallback.

---

## Multi-Platform Build Pipeline

`cargo-fabric` automatically selects an installed compiler toolchain for each target triple (`crates/cargo-fabric/src/builder.rs`):

| Target Condition | Selected Builder Tool |
| :--- | :--- |
| Target matches host triple | `cargo build` |
| `*-windows-msvc` when `cargo-xwin` is in `PATH` | `cargo-xwin xwin build` |
| `cargo-zigbuild` and `zig` are in `PATH` | `cargo-zigbuild zigbuild` |
| `cross` is in `PATH` | `cross build` |
| Installed `rustup` target `x86_64-pc-windows-gnu` + `x86_64-w64-mingw32-gcc` | `cargo build --target ...` |
| Installed `rustup` target `aarch64-unknown-linux-gnu` + `aarch64-linux-gnu-gcc` | `cargo build --target ...` |
| Installed `rustup` target `riscv64gc-unknown-linux-gnu` + `riscv64-linux-gnu-gcc` | `cargo build --target ...` |

By default (`strict_targets = false`), `--fat-jar` builds every available toolchain, skips foreign targets whose cross-linker isn't installed, and prints a `[WARNING]` summary of skipped targets at the end of packaging. Pass `--strict-targets` (or set `strict_targets = true` in `Cargo.toml`) in release CI to fail if any configured target cannot be compiled.

---

## Building for Windows (`x86_64` & `aarch64`) from Linux (`cargo-xwin` + Automatic Static CRT)

Cross-compiling `x86_64-pc-windows-msvc` or `aarch64-pc-windows-msvc` via `cargo-xwin` produces a clean PE32+ DLL with **zero dependency on Microsoft Visual C++ Redistributable (`VCRUNTIME140.dll`)**: `cargo-fabric` automatically appends `-C target-feature=+crt-static` into `CARGO_TARGET_<TRIPLE>_RUSTFLAGS` when invoking `cargo-xwin` or `*-windows-msvc` targets without affecting Linux GNU builds:

```bash
rustup target add x86_64-pc-windows-msvc aarch64-pc-windows-msvc
cargo install cargo-xwin --locked
export XWIN_ACCEPT_LICENSE=true

# Windows-only JAR (+crt-static injected automatically):
cargo fabric build --release \
  --target x86_64-pc-windows-msvc \
  -o target/fabric/my_mod-windows-x86_64.jar

# Universal Linux + Windows JAR in a single build:
cargo fabric build --release \
  --target x86_64-unknown-linux-gnu \
  --target x86_64-pc-windows-msvc
```

> **Tip:** Always pass `+crt-static` via target-scoped `CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS` rather than global `RUSTFLAGS`, because `cdylib` crates on Linux GNU targets reject `+crt-static`.

Resulting DLL imports under `+crt-static` depend only on standard built-in Windows OS DLLs (`KERNEL32.dll`, `ntdll.dll`, `bcryptprimitives.dll`, `api-ms-win-core-synch-l1-2-0.dll`).

---

## Other Cross-Compilation Recipes

### Linux ARM64 & macOS (`cargo-zigbuild`)

```bash
rustup target add aarch64-unknown-linux-gnu x86_64-apple-darwin aarch64-apple-darwin
cargo install cargo-zigbuild
# Ensure `zig` is installed on PATH, then:
cargo fabric build --release --fat-jar
```

### Inspecting Bundled Natives

Verify every native library inside your JAR:

```bash
cargo fabric inspect target/fabric/my_mod-0.1.0.jar
```

Expected JAR layout:

```text
META-INF/natives/
├── linux-x86_64/libmy_mod.so
├── linux-aarch64/libmy_mod.so
├── windows-x86_64/my_mod.dll
├── macos-x86_64/libmy_mod.dylib
└── macos-aarch64/libmy_mod.dylib
```

---

## Runtime Native Loading & Source Fallback

At mod initialization (`preLaunch` / static class init), the relocated loader class inside `dev/fabricrs/mod_<clean_id>/` detects OS and CPU architecture (`windows`/`macos`/`linux` + `x86_64`/`aarch64`/`riscv64`) and checks `/META-INF/natives/<platform>/<mapped_lib>`:

| `source_fallback` in `Cargo.toml` | Java Loader Class | Behavior When Precompiled Binary Is Missing |
| :--- | :--- | :--- |
| `"none"` *(default in `0.3.0`, or `--no-source-fallback`)* | `FlrThinLoader` | Minimal loader (~2.4 KB raw template); strips `META-INF/flr-src/` and fails fast with `UnsatisfiedLinkError` if the platform's precompiled binary is missing |
| `"self-contained"` | `FlrRuntimeLoader` | Extracts `/META-INF/flr-src/` (including rewritten local `.flr-deps/*` and `.flr/sdk.flridx`) to `.fabric-rs/cache/<mod_id>/<sha256_prefix>/`, runs offline-compatible `cargo build --release`, caches the resulting native library, and loads it |
| `"thin"` | `FlrRuntimeLoader` | Bundles only the mod crate under `META-INF/flr-src/` (expects `fabric-rs-sdk` to resolve from crates.io) |

You can force recompilation from embedded sources at runtime during testing via JVM system property:

```bash
java -Dfabric-rs.recompile=true -jar fabric-server-launch.jar nogui
```
