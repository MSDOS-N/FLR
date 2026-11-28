# Publishing Guide (`crates.io` & GitHub)

This runbook covers verifying and publishing the 5 FLR v2 workspace crates to `crates.io` and maintaining the public GitHub repository.

---

## Crate Naming Note

Because `fabric-rs` is already registered on `crates.io` by an unrelated project, the main Rust SDK package is named **`fabric-rs-sdk`** while keeping `[lib] name = "fabric_rs"`:
- Downstream mods specify `fabric-rs-sdk = "0.2"` in `Cargo.toml`.
- All Rust source files import `use fabric_rs::prelude::*;` transparently.
- Sibling crates keep clean workspace names: `fabric-rs-core`, `fabric-rs-codegen`, `fabric-rs-macros`, and `cargo-fabric`.

---

## Dependency & Publish Order

Crates MUST be published to `crates.io` in topological dependency order (wait 10–30 seconds between tiers so the sparse index updates):

```mermaid
flowchart LR
    Core["1. fabric-rs-core"] --> Codegen["2. fabric-rs-codegen"]
    Core --> Macros["3. fabric-rs-macros"]
    Codegen --> Macros
    Core --> SDK["4. fabric-rs-sdk (crates/fabric-rs)"]
    Macros --> SDK
    Core --> CLI["5. cargo-fabric"]
    Codegen --> CLI
```

1. **`fabric-rs-core`** (no internal path dependencies)
2. **`fabric-rs-codegen`** (depends on `fabric-rs-core = "0.2.0"`)
3. **`fabric-rs-macros`** (depends on `fabric-rs-core`, `fabric-rs-codegen`)
4. **`fabric-rs-sdk`** in `crates/fabric-rs` (depends on `fabric-rs-core`, `fabric-rs-macros`)
5. **`cargo-fabric`** (depends on `fabric-rs-core`, `fabric-rs-codegen`)

---

## Pre-Release Verification Checklist

Run these checks locally before publishing any tag or crate:

```bash
# 1. Workspace unit, integration, and JVM -Xverify:all tests
cargo test --workspace

# 2. Strict rustdoc verification (matches docs.rs offline build)
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps

# 3. Verify package file lists (especially assets/** inside fabric-rs-codegen!)
cargo package --list -p fabric-rs-core
cargo package --list -p fabric-rs-codegen
cargo package --list -p fabric-rs-macros
cargo package --list -p fabric-rs-sdk
cargo package --list -p cargo-fabric

# 4. Dry-run tier 1 packaging
cargo publish --dry-run -p fabric-rs-core
```

Verify that `cargo package --list -p fabric-rs-codegen` contains:
- `assets/dev/fabricrs/loader/FlrRuntimeLoader.class`
- `assets/dev/fabricrs/loader/FlrThinLoader.class`
- `java_src/dev/fabricrs/loader/FlrRuntimeLoader.java`
- `java_src/dev/fabricrs/loader/FlrThinLoader.java`
- `README.md`

---

## Executing `cargo publish`

Verify your email on `https://crates.io/settings/profile` and authenticate once via `cargo login`, then publish tier-by-tier with `&&` so failures stop immediately:

```bash
cargo publish -p fabric-rs-core && sleep 20 && \
cargo publish -p fabric-rs-codegen && sleep 20 && \
cargo publish -p fabric-rs-macros && sleep 20 && \
cargo publish -p fabric-rs-sdk && \
cargo publish -p cargo-fabric
```

---

## GitHub Repository Hygiene Checklist

Before running `git add`, ensure `.gitignore` excludes local test environments and third-party artifacts:
- `Test_server/` (Minecraft server JARs, EULA, worlds, logs)
- `.fabric/` (Minecraft server caches and processed mods)
- `examples/create-rs-test/` (local test sandbox with external assets/sources)
- `*.zip`, `*.jar`, `*.log`, `.flr/`, `.fabric-rs/`, `target/`

Verify what Git would commit before your initial commit:

```bash
git status --ignored
git ls-files --others --exclude-standard | head -n 50
```
