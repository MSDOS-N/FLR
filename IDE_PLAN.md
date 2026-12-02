# Implementation Plan: FLR Studio IDE (GPUI + 3D Scene Sandbox + rust-analyzer + Visual Blueprints)

## Goal Description

Design and implement **FLR Studio** — a specialized, cross-platform (`Linux Wayland/X11`, `Windows`, `macOS`) desktop IDE built with **GPUI** (`gpui-kit` / `gpui-pre` + `gpui-component`) for developing Minecraft Fabric mods in Rust using **FLR v2** (`fabric-rs-sdk`, `cargo-fabric`, `fabric-rs-core`, `fabric-rs-codegen`).

The IDE unifies the entire FLR v2 mod development lifecycle in one native GPU-accelerated workspace:
1. **3D Scene & Model Sandbox (`wgpu 30`)**: Editing and live preview of Minecraft JSON models (`models/block/*.json`, `models/item/*.json`, `blockstates/*.json`), Blockbench `.bbmodel`, `.obj`/`.gltf`, `.nbt` schematics/structures, `VoxelShape`/hitbox authoring linked directly to `fabric_rs` Rust code, UV editing, keyframe animation timeline, and particle/shader preview.
2. **Rust Code Editor + `rust-analyzer` + FLR `.flridx` Intelligence**: Full LSP client (`rust-analyzer` over JSON-RPC stdio) augmented with live `.flr/sdk.flridx` autocompletion, JVM descriptor validation, and stub generation for `#[mixin]`, `#[subclass]`, `#[override_method]`, `#[access_widener]`, and `bind_class!`.
3. **Visual Blueprints Editor (`.flrgraph` -> `src/generated/*.rs`)**: Execution + Data Flow node graph generating idiomatic `fabric_rs` Rust modules with custom Rust node support and reverse diagnostic mapping from `rust-analyzer` / `cargo` directly onto graph nodes.
4. **Full IDE & FLR Tooling Suite**:
   - Direct `cargo-fabric` library integration (`sync`, `build`, `deploy`, `--fat-jar`, `watch --hot-reload`) + visual `[package.metadata.fabric]` editor + `Test_server` / Prism Launcher runner with log/stacktrace parsing and 1-click `HotReloadSession` updates.
   - `.flridx` SDK Class Browser (Mojmap ↔ Intermediary) and `.jar`/`.class` Bytecode Inspector (`FLRMET02`).
   - 2D Pixel Texture Editor (live-linked to the 3D viewport), Blockstate/Item definition editors, Recipe/Loot-Table/Tag/Worldgen builders, and `lang/*.json` localization editor.
   - Multi-perspective GPUI `DockArea` shell, integrated cross-platform PTY terminal (`portable-pty`), Git integration, Command Palette (`Ctrl+Shift+P`), Global Search/Replace, Undo/Redo command stack, and Autosave/Recovery.
   - Native + JVM Debugger (`lldb-dap`/`gdb` DAP for `cdylib` Rust breakpoints inside JVM + JDWP/telemetry inspector).

---

## Architecture Overview

```mermaid
flowchart TB
    subgraph RootRepo["FLR_v2 Root Workspace (crates.io SDK)"]
        Core["fabric-rs-core (.flridx, manifest, FLRMET02, queries)"]
        Codegen["fabric-rs-codegen (class_reader, jvm_writer, rust_emitter)"]
        SDK["fabric-rs-sdk (HotReloadSession v2, API)"]
        CargoFabric["cargo-fabric ([lib] + [bin], ToolchainEvent sink)"]
    end

    subgraph IDEWorkspace["ide/ Nested Workspace (FLR Studio)"]
        App["flr-ide-app (GPUI Shell, DockArea, Perspectives, Git, Command Palette)"]
        IdeCore["flr-ide-core (Project Model, Undo/Redo, Settings, Paths, Search)"]
        Toolchain["flr-ide-toolchain (cargo-fabric bridge, Server/Prism Runner, Hot-Reload)"]
        Terminal["flr-ide-terminal (portable-pty + VT grid)"]
        Editor["flr-ide-editor (InputState, rust-analyzer LSP, .flridx overlay)"]
        V3D["flr-ide-viewport3d (wgpu 30: MC JSON, .bbmodel, .nbt, Gizmos, Timeline, VFX)"]
        Graph["flr-ide-graph (Blueprints Canvas, .flrgraph -> .rs, Node Diagnostics)"]
        Assets["flr-ide-assets (2D Pixel Editor, Recipes/Loot/Lang, Manifest UI, SDK/JAR Inspector)"]
        Debugger["flr-ide-debugger (DAP lldb-dap + JDWP + Telemetry)"]
    end

    App --> IdeCore & Toolchain & Terminal & Editor & V3D & Graph & Assets & Debugger
    Toolchain --> CargoFabric
    Editor --> Core & Codegen
    Assets --> Core & Codegen
    Graph --> Core
    V3D --> IdeCore
```

---

## User Review Required

> [!IMPORTANT]
> **Nested Workspace & `cargo-fabric` Library Extraction (Milestone 0):**
> - Root [`Cargo.toml`](file:///home/msdos-n/Загрузки/FLR_v2/Cargo.toml) will add `"ide"` to `exclude` so `gpui-kit`, `wgpu`, `portable-pty`, and platform windowing dependencies never bloat SDK crates published to `crates.io` (`fabric-rs-sdk`, `cargo-fabric`) or existing SDK CI.
> - [`crates/cargo-fabric`](file:///home/msdos-n/Загрузки/FLR_v2/crates/cargo-fabric/Cargo.toml) will be refactored to expose `[lib]` (`src/lib.rs`) alongside `[[bin]]` (`src/main.rs`), replacing direct `println!`/`eprintln!` inside pipeline functions with a `ToolchainReporter` callback/channel while preserving identical CLI output.

> [!IMPORTANT]
> **GPUI & `wgpu` Interop Strategy:**
> - `gpui-kit = "0.12"` pulls `gpui-pre = "0.3.15"`, `gpui-component = "0.12.0"` (including `DockArea`, `InputState`, `tree-sitter-*`), and `gpui-pre-wgpu = "0.3.15"` backed by `wgpu = "30.0.1"`.
> - For maximum stability across Linux (`Wayland`/`X11`), Windows (`DX12`/`Vulkan`), and macOS (`Metal`), `flr-ide-viewport3d` will abstract presentation behind a `ViewportPresenter` trait: defaulting to a dedicated offscreen `wgpu 30` MSAA render target streamed into a double-buffered `gpui::RenderImage` (avoiding fragile private `gpui_wgpu` fork APIs), with an optional fast-path feature if direct `wgpu::Texture` sharing is available in `gpui-pre`.

> [!WARNING]
> **Hot-Reload ABI Expansion (`HotReloadVTable`):**
> - [`crates/fabric-rs/src/hot_reload.rs`](file:///home/msdos-n/Загрузки/FLR_v2/crates/fabric-rs/src/hot_reload.rs) currently defines `HOT_RELOAD_ABI_VERSION = 1` with only `on_tick` and `on_command`. Extending it to support live graph dispatch, active closure telemetry, and resource reload hooks requires bumping or extending `HotReloadVTable` cleanly while maintaining ABI validation.

---

## Proposed Changes

Implementation is divided into **7 verifiable milestones (`M0`–`M6`)**. Every milestone compiles cleanly, passes automated tests, and produces a runnable application before moving to the next.

---

### Milestone 0: SDK & Toolchain Foundations (FLR_v2 Core Prep)

Prepare the existing FLR v2 crates so the IDE can invoke `cargo-fabric` in-process, query `.flridx` with fuzzy suggestions, and drive extended hot-reloading.

#### [MODIFY] [Cargo.toml](file:///home/msdos-n/Загрузки/FLR_v2/Cargo.toml)
- Exclude the nested IDE workspace from root SDK builds:
  ```toml
  exclude = ["examples/create-rs-test", "ide"]
  ```

#### [MODIFY] [Cargo.toml](file:///home/msdos-n/Загрузки/FLR_v2/crates/cargo-fabric/Cargo.toml) & [main.rs](file:///home/msdos-n/Загрузки/FLR_v2/crates/cargo-fabric/src/main.rs)
#### [NEW] [lib.rs](file:///home/msdos-n/Загрузки/FLR_v2/crates/cargo-fabric/src/lib.rs)
- Expose `builder`, `jar_packager`, `source_bundler`, `toolchain`, `tree_shaker`, and `watcher` as public modules under `pub mod` in `cargo_fabric` library crate.
- Introduce structured progress/cancellation primitives:
  ```rust
  #[derive(Debug, Clone)]
  pub enum ToolchainEvent {
      StageStarted { stage: String, detail: String },
      LogLine { is_stderr: bool, line: String },
      TargetCompiled { triple: String, binary_path: PathBuf },
      Warning(String),
      JarPackaged { output_jar: PathBuf },
      HotReloadStaged { lib_path: PathBuf, trigger_path: PathBuf },
      Finished { success: bool, summary: String },
  }

  pub trait ToolchainReporter: Send + Sync {
      fn emit(&self, event: ToolchainEvent);
  }
  ```
- Add `BuildOptions`, `SyncOptions`, `WatchOptions`, `InspectReport` structs (extracting `cmd_inspect` logic from `main.rs` into structured `inspect_jar(path: &Path) -> Result<InspectReport, String>` so the IDE's Bytecode Inspector reads structured class/native/`fabric.mod.json`/`FLRMET02` data directly).
- Support `cancel_flag: Option<Arc<AtomicBool>>` inside `compile_mod_targets` and `run_watch`.

#### [NEW] [query.rs](file:///home/msdos-n/Загрузки/FLR_v2/crates/fabric-rs-core/src/query.rs)
#### [MODIFY] [lib.rs](file:///home/msdos-n/Загрузки/FLR_v2/crates/fabric-rs-core/src/lib.rs) & [validate.rs](file:///home/msdos-n/Загрузки/FLR_v2/crates/fabric-rs-macros/src/validate.rs)
- Extract pure string/index search & validation logic (`levenshtein`, `suggest_similar`, `search_classes(idx, prefix, limit)`, `suggest_methods(idx, owner, prefix)`, `suggest_fields(idx, owner, prefix)`, `validate_descriptor_syntax`) into `fabric_rs_core::query`.
- Update `fabric-rs-macros/src/validate.rs` to call `fabric_rs_core::query` so IDE autocomplete/diagnostics and macro compile-time checks never drift.

#### [MODIFY] [hot_reload.rs](file:///home/msdos-n/Загрузки/FLR_v2/crates/fabric-rs/src/hot_reload.rs)
- Add `HotReloadVTableV2` (or additive fields gated behind `HOT_RELOAD_ABI_VERSION = 2` with fallback compatibility for v1) including:
  - `on_graph_dispatch: Option<extern "C" fn(*const u8, usize) -> i32>` (for Blueprint graph hot-swaps)
  - `on_resource_sync: Option<extern "C" fn(*const u8, usize) -> i32>`
  - `active_telemetry: Option<extern "C" fn() -> HotReloadTelemetry>` (`#[repr(C)]` struct with closure count & reload timestamp).

---

### Milestone 1: Nested Workspace `ide/`, Cross-Platform Core, GPUI Shell, PTY Terminal & Toolchain Runner

Stand up the runnable **FLR Studio** desktop shell on `gpui-kit` with docking/tiling perspectives, project explorer, Git status, integrated PTY terminal, Command Palette, and live `cargo-fabric` + `Test_server`/Prism runner.

#### [NEW] [ide/Cargo.toml](file:///home/msdos-n/Загрузки/FLR_v2/ide/Cargo.toml)
```toml
[workspace]
resolver = "2"
members = [
    "crates/flr-ide-core",
    "crates/flr-ide-toolchain",
    "crates/flr-ide-terminal",
    "crates/flr-ide-editor",
    "crates/flr-ide-viewport3d",
    "crates/flr-ide-graph",
    "crates/flr-ide-assets",
    "crates/flr-ide-debugger",
    "crates/flr-ide-app",
]

[workspace.package]
version = "0.1.0"
edition = "2024"
license = "MIT"

[workspace.dependencies]
fabric-rs-core = { path = "../crates/fabric-rs-core" }
fabric-rs-codegen = { path = "../crates/fabric-rs-codegen" }
cargo-fabric = { path = "../crates/cargo-fabric" }
gpui-kit = { version = "0.12", default-features = false, features = [
    "gpui-pre", "component", "assets", "x11",
    "syntect", "tree-sitter-rust", "tree-sitter-toml", "tree-sitter-json"
] }
wgpu = "30"
glam = { version = "0.29", features = ["serde"] }
serde = { version = "1.0", features = ["derive"] }
serde_json = "1.0"
toml = "0.8"
tokio = { version = "1", features = ["full"] }
anyhow = "1.0"
thiserror = "2.0"
walkdir = "2.5"
notify = "7"
image = "0.25"
zip = { version = "2.2", default-features = false, features = ["deflate"] }
```
*(Linux builds enable `gpui-pre-platform/wayland` alongside `x11`; Windows/macOS use `gpui-kit` native platform features.)*

#### [NEW] `ide/crates/flr-ide-core` (`src/lib.rs`, `project.rs`, `paths.rs`, `undo.rs`, `settings.rs`, `search.rs`, `git.rs`)
- **`ModProject`**: opens any FLR mod directory (`Cargo.toml` with `[package.metadata.fabric]`) or creates one via `cargo_fabric` scaffolding; tracks `src/`, `assets/<ns>/`, `data/<ns>/`, `graphs/`, `.flr/sdk.flridx`, and `SdkIndex` arc-swap cache.
- **`PlatformPaths`**: cross-platform discovery (`cfg(target_os = "linux" | "windows" | "macos")`) for:
  - `rust-analyzer`, `rustfmt`, `cargo`, `rustup`
  - Prism Launcher instances (`~/.local/share/PrismLauncher/instances`, `%APPDATA%/PrismLauncher/instances`, `~/Library/Application Support/PrismLauncher/instances`)
  - Local Fabric servers (e.g. `Test_server/`, `Test_Server_1.20.1/`)
  - Debuggers (`lldb-dap`, `rust-gdb`) and `java` / `javac`.
- **`UndoStack` & `Command` trait**: unified reversible command history (`execute`, `undo`, `redo`, `merge_consecutive`) shared per document/scene/graph plus global project undo.
- **`WorkspaceSettings` & `AutosaveJournal`**: JSON/TOML config persistence, keymap overrides, and periodic dirty-buffer crash recovery snapshots under `.flr/ide-recovery/`.
- **`ProjectSearcher`**: multi-threaded regex/literal search & replace across `src/`, `assets/`, `data/`, `graphs/`.
- **`GitClient`**: repository status, diff hunks, stage/unstage, commit, and branch switcher (`git2` / `git` CLI fallback).

#### [NEW] `ide/crates/flr-ide-toolchain` (`src/lib.rs`, `runner.rs`, `log_parser.rs`)
- Async Tokio task runner invoking `cargo_fabric` (`sync`, `build`, `build --fat-jar`, `deploy`, `watch --hot-reload`) streaming `ToolchainEvent` into GPUI views.
- **`MinecraftProcessRunner`**: spawns local Fabric server (`java -Xmx2G -jar fabric-server-launch.jar nogui` or Prism launch command) with optional JDWP agent flag (`-agentlib:jdwp=transport=dt_socket,server=y,suspend=n,address=127.0.0.1:<port>`) and stdin writer (sending `/reload`, `/flrtest`, `/stop`).
- **`LogParser`**: parses Minecraft `[HH:MM:SS] [Server thread/ERROR]`, `[fabric-rs]`, and Rust panic/JNI stacktraces into clickable diagnostic entries (`file:line` jump).
- **1-Click Hot-Reload**: triggers incremental `cdylib` build → stages `config/<clean_id>/hot_reload/` → touches `reload.trigger` → syncs modified `assets/`/`data/` into test server/datapack & sends `/reload` if server is running.

#### [NEW] `ide/crates/flr-ide-terminal` (`src/lib.rs`, `pty.rs`, `view.rs`)
- `portable-pty` PTY spawner (bash/zsh on Linux/macOS, PowerShell/cmd on Windows) + `vt100` (or `alacritty_terminal`) screen buffer.
- GPUI `canvas` terminal grid renderer supporting ANSI 256/truecolor, scrollback, text selection/copy/paste, resize events, and `Ctrl+Click` on `src/...:line:col` paths to open the file in the Code Editor.

#### [NEW] `ide/crates/flr-ide-app` (`src/main.rs`, `shell.rs`, `dock.rs`, `explorer.rs`, `palette.rs`, `problems.rs`)
- Boots `gpui_kit` application (`gpui_platform::application()`) with `gpui_component::Root` + `DockArea`.
- **Workspace Perspectives** (saved/restored dock layouts):
  - `Modding (Code)` (File Tree + SDK Outline + Code Editor + Problems/Terminal/Runner)
  - `3D Studio` (Outliner + 3D Viewport + UV/Properties + Animation Timeline)
  - `Blueprints` (Node Palette + Graph Canvas + Node Inspector + Generated Rust Preview)
  - `Assets & Data` (Asset Tree + 2D Texture/Blockstate/Recipe Editor + Live 3D Preview)
  - `Run & Debug` (Breakpoints/Callstack/Variables + Code + Server Console + Telemetry)
- **Command Palette (`Ctrl+Shift+P`)**, Quick Open (`Ctrl+P`), Status Bar (active MC version e.g. `MC 26.3`, `.flridx` class count, `rust-analyzer` indexing status, `cargo-fabric` build status, hot-reload indicator).

---

### Milestone 2: Code Editor, Full `rust-analyzer` LSP Client & FLR `.flridx` Intelligence

Deliver a responsive Rust/TOML/JSON code editor backed by `rust-analyzer` and enriched with FLR v2 domain intelligence.

#### [NEW] `ide/crates/flr-ide-editor` (`src/lib.rs`, `lsp_client.rs`, `flr_assist.rs`, `editor_view.rs`, `diff_view.rs`)
- **`LspClient` (`rust-analyzer`)**:
  - Spawns `rust-analyzer` with `FLR_SDK_INDEX` set to the project's `.flr/sdk.flridx` (so proc-macros like `bind_class!`, `#[mixin]`, `#[subclass]` expand accurately inside `rust-analyzer`!).
  - Full JSON-RPC `Content-Length` framed async transport supporting:
    - `initialize` (with `procMacro.enable: true`, `cargo.buildScripts.enable: true`, `inlayHints`, `diagnostics`)
    - Incremental `textDocument/didChange`, `didOpen`, `didSave`, `didClose`
    - `textDocument/publishDiagnostics` → Editor squiggles + `Problems` panel
    - `textDocument/completion` & `completionItem/resolve`
    - `textDocument/hover`, `textDocument/signatureHelp`
    - `textDocument/definition`, `textDocument/references`, `textDocument/rename`
    - `textDocument/inlayHint`, `textDocument/codeAction` (quick-fixes), `textDocument/formatting`
    - `rust-analyzer/expandMacro` (inspect generated `#[mixin]`, `#[subclass]`, `bind_class!` Rust code inline!).
- **`FlrLspOverlay` (`.flridx` Smart Assistant)**:
  - Parses current Rust buffer via `tree-sitter-rust` / cursor context around the caret to detect FLR contexts:
    1. `#[mixin(target = "...")]`, `#[subclass(extends = "...")]`, `#[access_widener(..., class = "...")]`, `bind_class!("...")` → suggests classes from `SdkIndex` (filtered by `net/minecraft/`, `net/fabricmc/`, etc.) with Mojmap/Intermediary preview!
    2. `#[inject(method = "...")]`, `#[override_method(name = "...", desc = "...")]`, `constructors = ["..."]` → resolves owner class from enclosing `#[mixin]` / `#[subclass]`, lists exact methods & JVM descriptors from `SdkIndex`!
    3. `id!("ns", "path")` → suggests existing assets/models/textures/items in `assets/<ns>/`!
  - Runs instant local `.flridx` diagnostics via `fabric_rs_core::query` (marking unknown Java classes/methods with Levenshtein `"Did you mean"` quick-fixes before `cargo check` even finishes!).
  - **"Generate from `.flridx`" Code Action**: turns any class/method in `.flridx` into a ready `bind_class!`, `#[subclass]` method override stub, or `#[mixin(inject)]` skeleton.
- **`CodeEditorView`**: wraps `gpui_component::input::InputState` with `tree-sitter-rust`/`toml`/`json`, multi-tab dirty indicators, gutter breakpoint toggle (hooked to M6), breadcrumb symbol bar, split diff viewer for Git changes, and floating hover/completion popups.

---

### Milestone 3: 3D Scene & Model Sandbox (`wgpu 30`)

Build the full Minecraft 3D Scene, Model, Schematic, Animation, and Shader Sandbox embedded inside GPUI.

#### [NEW] `ide/crates/flr-ide-viewport3d` (`src/lib.rs`, `renderer.rs`, `camera.rs`, `formats/`, `gizmos.rs`, `scene.rs`, `timeline.rs`, `vfx.rs`, `voxel_codegen.rs`, `ui.rs`)
- **Rendering Core (`renderer.rs`, `wgpu = "30"`)**:
  - Cross-platform `wgpu` headless/offscreen device (`Vulkan` / `DX12` / `Metal`), 4x MSAA color target + `Depth32Float` + `R32Uint` **Picking ID buffer** (GPU pixel-exact selection of blocks, cuboids, bones, gizmo axes, and entities!).
  - Double-buffered `Rgba8` → BGRA `gpui::RenderImage` upload pipeline (zero UI thread stalls; async GPU readback / staging ring buffer, plus resize throttling).
  - Minecraft-authentic rendering pipeline: crisp nearest-neighbor (`FilterMode::Nearest`) texture atlas sampling, per-face directional Minecraft shading + screen-space/baked ambient occlusion, wireframe/grid overlays, gizmo X/Y/Z overlay pass (depth-clear pass), and customizable **Shader Playground** WGSL pass.
- **Importers & Exporters (`formats/`)**:
  - **Minecraft JSON (`mc_json.rs`)**: full `models/block/*.json`, `models/item/*.json` (`parent` resolution chain including `cube_all`, `cube_column`, `generated`, `elements` `from`/`to`/`rotation`/`shade`/`faces`/`uv`/`tintindex`, `display` firstperson/thirdperson/gui/ground transforms), and `blockstates/*.json` (`variants` + `multipart` preview).
  - **Blockbench (`bbmodel.rs`)**: `.bbmodel` JSON parser/exporter supporting `elements` (cubes/meshes), `outliner` bone hierarchy & pivot points, embedded PNG `textures`, and `animations` keyframes.
  - **Standard 3D (`mesh_io.rs`)**: `.obj`/`.mtl` (`tobj`) and `.gltf`/`.glb` (`gltf`) import for custom entity/BlockEntity meshes and Create-style flywheel/waterwheel assets (like `examples/create-rs-test/assets/create/models/block/water_wheel/`).
  - **Minecraft NBT Schematics (`nbt_schematic.rs`)**: pure-Rust GZip/Zlib + NBT reader/writer for `.nbt` structures (`size`, `palette`, `blocks`, `entities`) with greedy/face-culled chunk meshing so users can load multi-block structures or test scenes!
- **Interactive Scene Editing (`scene.rs`, `gizmos.rs`, `voxel_codegen.rs`)**:
  - Orbit / Pan / WASD Fly camera, Orthographic (Front/Top/Right) ↔ Perspective toggle, UV/Texture projection view.
  - **Transform Gizmos**: Translate, Rotate, Scale, and **Face-Extrude / Box-Resize** handles with snapping (`1 px` = `1/16` block, `0.5 px`, `0.25 px`, `22.5°` MC element angles).
  - **`VoxelShape` / Hitbox Authoring Mode**: overlay collision/outline boxes directly on top of a block/structure, boolean-union preview, and **1-click live Rust code generation**:
    ```rust
    // Generated directly into clipboard or linked #[subclass] Block method:
    VoxelShape::or_all(ctx, &[
        VoxelShape::box_shape(ctx, 0.0, 0.0, 0.0, 16.0, 4.0, 16.0)?,
        VoxelShape::box_shape(ctx, 4.0, 4.0, 4.0, 12.0, 12.0, 12.0)?,
    ])
    ```
- **Animation Timeline & Particle/Shader Sandbox (`timeline.rs`, `vfx.rs`)**:
  - Keyframe timeline panel (`gpui::canvas` tracks for bone `position`, `rotation`, `scale` with linear/catmull-rom/step interpolation), scrubbing, playback loop, and export to `.bbmodel` animations or Rust keyframe structs for `BlockEntityRenderer` / `EntityRenderer`.
  - Particle emitter inspector (spawn rate, velocity cone, gravity, lifetime, sprite sheet frames, color ramp) rendered with camera-facing instanced quads in `wgpu`.
  - Live WGSL Shader editor tab inside 3D Studio for testing custom post-process or entity shaders with live compile errors.

---

### Milestone 4: Visual Blueprints Code Editor (`.flrgraph` → `fabric_rs` Rust)

Create a visual node-based programming editor tightly coupled to `fabric-rs-sdk` and `rust-analyzer`.

#### [NEW] `ide/crates/flr-ide-graph` (`src/lib.rs`, `model.rs`, `palette.rs`, `codegen.rs`, `canvas.rs`, `diagnostics.rs`)
- **Graph Schema (`model.rs`, `.flrgraph` JSON)**:
  - Dual-pin model (Unreal Blueprints style):
    - **Execution Pins** (`ExecIn` / `ExecOut`) controlling sequential control flow and early error return (`Result<_, FabricError>`).
    - **Typed Data Pins**: `JvmContext`, `Level`, `ServerLevel`, `BlockPos`, `BlockState`, `Entity`, `LivingEntity`, `Player`, `ServerPlayer`, `ItemStack`, `CompoundTag`, `Identifier`, `InteractionResult`, `Direction`, `i32`, `i64`, `f32`, `f64`, `bool`, `String`, `Vec<T>`, `Option<T>`.
- **Built-in FLR Node Palette (`palette.rs`)**:
  - **Entrypoints & Events**: `OnModInit (#[mod_init])`, `OnClientInit`, `OnServerStarted`, `OnServerTick`, `OnLevelTick`, `OnBlockUse (useWithoutItem)`, `OnBlockBreak`, `OnAttackEntity`, `OnCommandRegister (/cmd)`, `OnLootModify`, `OnPayloadReceive`.
  - **Control Flow**: `IfBranch`, `ForEach`, `MatchOption`, `MatchResult`, `Sequence`, `LocalVarGet/Set`, `StaticAtomicCounter`.
  - **Minecraft & FLR Operations**: `RegisterItem`, `RegisterBlockWithItem`, `GetBlockState`, `SetBlockState`, `SpawnItemEntity`, `SendMessage`, `AddEffect`, `SendParticles`, `PlaySound`, `ReadNbtInt/String`, `WriteNbtInt/String`, `BindClassCall` (dynamically parameterized from `.flridx`!).
  - **Custom Rust Escape Hatches**:
    1. `CustomRustSnippetNode` (inline Rust expression/statement with typed input/output pins).
    2. **Auto-discovered `#[flr_node]` / `/// @flr_node` Rust functions** from `src/` parsed via `syn` so users can write heavy math/algorithms in Rust and wire them visually in Blueprints!
- **Deterministic Codegen & Reverse Diagnostics (`codegen.rs`, `diagnostics.rs`)**:
  - Topological + control-flow AST lowering emitting clean, `rustfmt`-formatted Rust files under `src/generated/<graph_id>.rs` + wiring `pub mod generated;` in `src/lib.rs`.
  - Emits a **`GraphSourceMap`** (`Vec<(Range<usize>, NodeId, Option<PinId>)>`). Whenever `rust-analyzer` or `cargo check` emits a diagnostic in `src/generated/<graph_id>.rs`, `diagnostics.rs` maps the byte span back to the exact `(NodeId, PinId)`, highlights the node with an error badge + tooltip, and allows clicking **"Jump to Generated Rust"**.
- **Interactive GPUI Graph Canvas (`canvas.rs`)**:
  - Smooth pan/zoom, spatial grid snapping, cubic Bezier typed wires (color-coded by pin type + type-compatibility validation on drag), box selection, copy/paste, node search popup (`Right-Click` / `Tab`), comment frames, and minimap.

---

### Milestone 5: Minecraft Asset, Data Pack, Manifest & SDK/Bytecode Editors

Complete all missing domain-specific modding editors so users never have to hand-edit raw JSON/TOML unless they want to.

#### [NEW] `ide/crates/flr-ide-assets` (`src/lib.rs`, `pixel_editor.rs`, `blockstate_editor.rs`, `datapack_editors.rs`, `manifest_editor.rs`, `sdk_browser.rs`, `jar_inspector.rs`, `audio.rs`)
- **2D Pixel Texture Editor (`pixel_editor.rs`)**:
  - Tabbed editor for `assets/<ns>/textures/**/*.png` (`16x16`, `32x32`, `64x64`, arbitrary atlas).
  - Tools: Pencil, Eraser, Flood Fill, Color Picker, Line, Rectangle, Mirror X/Y, Palette swatches, Layer opacity, Zoom/Pixel grid.
  - **Live 3D Sync**: broadcasts in-memory RGBA buffer updates to `flr-ide-viewport3d` on every stroke so painting a texture updates the 3D block/entity model instantaneously!
- **Blockstate & Item Model Definition Editor (`blockstate_editor.rs`)**:
  - Visual variant grid (`facing`, `axis`, `lit`, `waterlogged`, etc.) & multipart rule builder for `assets/<ns>/blockstates/*.json` with live 3D miniature preview per variant.
  - Visual editor for `1.21.4+ / 26.3+` `assets/<ns>/items/*.json` (and previewing `cargo-fabric` auto-generation behavior).
- **Data Pack Editors (`datapack_editors.rs`)**:
  - **Recipe Builder**: 3x3 Crafting grid (shaped/shapeless), Furnace/Blast/Smoker/Campfire, Stonecutting, Smithing — with item ID/tag picker populated from `assets/` + vanilla Minecraft registries.
  - **Loot Table Builder**: pools, rolls, conditions, functions, entries.
  - **Tag Editor** (`data/<ns>/tags/{block,item,entity_type}/*.json`) & **Biome Modification / Worldgen Editor** matching `fabric_rs::api::worldgen`.
  - **Localization Table Editor**: side-by-side grid editing `assets/<ns>/lang/en_us.json`, `ru_ru.json`, etc., highlighting missing translations and `Component::translatable` keys referenced in Rust code!
  - **Sound Preview (`audio.rs`)**: inspect `assets/<ns>/sounds/*.ogg` & `sounds.json` (optional playback via `rodio` behind a non-blocking audio feature).
- **Visual `Cargo.toml` `[package.metadata.fabric]` Editor (`manifest_editor.rs`)**:
  - Form UI backed by `FabricManifest` (`fabric_rs_core::manifest`): mod ID, name, version, environment (`*`/`client`/`server`), MC version selector (`1.20.1`..`26.3+`), Fabric Loader/API versions, dependencies table, `--fat-jar` target triple checkboxes, `source_fallback`, and `access_widener` path — preserving non-fabric TOML sections via `toml_edit`.
- **SDK & Bytecode Inspector (`sdk_browser.rs`, `jar_inspector.rs`)**:
  - Searchable tree of `.flr/sdk.flridx` (`SdkIndex`) showing Mojmap ↔ Intermediary names, superclass/interface hierarchy, access flags, constructors, methods, fields, and origin (`Minecraft` / `FabricLoader` / `FabricApi`).
  - Action buttons on any class/method/field: **"Copy `bind_class!`", "Insert `#[subclass]` Override", "Insert `#[mixin]` Hook", "Add `#[access_widener]`"**.
  - **JAR & Class Inspector**: runs `cargo_fabric::inspect_jar` + `fabric_rs_codegen::parse_class_bytes` to display synthesized `dev/fabricrs/mod_<clean_id>/*.class`, constant pool, fields, methods, `fabric.mod.json`, `mixins.json`, `refmap.json`, natives, and `FLRMET02` metadata.

---

### Milestone 6: Native + JVM Debugger (DAP + JDWP) & Telemetry Profiler

Provide source-level debugging across the Rust `cdylib` / JVM boundary plus runtime diagnostics.

#### [NEW] `ide/crates/flr-ide-debugger` (`src/lib.rs`, `dap_client.rs`, `jdwp_client.rs`, `telemetry.rs`, `ui.rs`)
- **Native Rust DAP Client (`dap_client.rs`)**:
  - Implements Debug Adapter Protocol JSON-RPC over stdio/TCP connecting to `lldb-dap` (Linux/macOS/Windows) or `CodeLLDB`/`rust-gdb`.
  - Attaches to or launches the Minecraft Fabric JVM (`java` running `Test_server` or Prism client) with `cdylib` DWARF/PDB symbols loaded.
  - Supports source breakpoints in `src/*.rs` (and reverse-mapped breakpoints on `.flrgraph` nodes!), conditional breakpoints, Pause/Continue/StepOver/StepInto/StepOut, Call Stack, Locals/Watch variables, and Disassembly view.
- **Lightweight JDWP Inspector (`jdwp_client.rs`)**:
  - Connects to the JVM JDWP debug socket (when launched in Debug mode from `flr-ide-toolchain`) to list live Java threads (`Server thread`, `Render thread`), inspect loaded `dev.fabricrs.mod_<clean_id>.*` classes, and correlate JNI boundary pauses.
- **FLR Live Telemetry Panel (`telemetry.rs`)**:
  - Polls `HotReloadVTableV2` telemetry & `flr-ide-viewport3d` frame metrics to graph 3D viewport FPS/frametime, active JNI `GlobalRef` closure count (`active_closure_count()`), hot-reload sequence/status, and Test Server tick rate / heap stats.

---

## Verification Plan

Each milestone is verified before advancing to the next. All tests will be run from the workspace directories without skipping or relaxing assertions.

### Automated Tests

1. **Milestone 0 (`FLR_v2` Root Workspace)**:
   - `cargo test --workspace` (verifies `fabric-rs-core::query`, `fabric-rs-macros`, `fabric-rs-codegen`, `fabric-rs`, `cargo-fabric` library refactor, and `examples/showcase-mod`).
   - `cargo run -p cargo-fabric -- --help` & `cargo run -p cargo-fabric -- inspect ...` (CLI backward compatibility).

2. **Milestone 1 (`ide/` Core, Toolchain, Terminal, Shell)**:
   - `cargo test --manifest-path ide/Cargo.toml -p flr-ide-core -p flr-ide-toolchain -p flr-ide-terminal` (unit tests for `UndoStack`, `PlatformPaths`, `ModProject` parsing `examples/showcase-mod`, `LogParser`, `ToolchainEvent` streaming, PTY echo/resize test).
   - `cargo check --manifest-path ide/Cargo.toml --workspace`.

3. **Milestone 2 (`flr-ide-editor`)**:
   - `cargo test --manifest-path ide/Cargo.toml -p flr-ide-editor` (JSON-RPC framing & mock LSP tests, `.flridx` cursor context detection on `examples/showcase-mod/src/lib.rs`, Levenshtein quick-fix generation, plus an integration test spawning the installed `/usr/lib/rustup/bin/rust-analyzer` on `examples/showcase-mod` to verify `initialize` + diagnostics/completions).

4. **Milestone 3 (`flr-ide-viewport3d`)**:
   - `cargo test --manifest-path ide/Cargo.toml -p flr-ide-viewport3d` (parsing `examples/showcase-mod/assets/showcase_mod/models/block/rust_reactor.json`, `examples/create-rs-test/assets/create/models/block/cogwheel.json`, `.bbmodel`, `.nbt` structure round-trip, `VoxelShape` Rust codegen output, and headless `wgpu` offscreen render + picking ID test on Vulkan/software adapter).

5. **Milestone 4 (`flr-ide-graph`)**:
   - `cargo test --manifest-path ide/Cargo.toml -p flr-ide-graph` (serialization of `.flrgraph`, topological Rust codegen compilation check via `rustc`/`cargo check` on generated module, `GraphSourceMap` reverse diagnostic mapping test).

6. **Milestone 5 (`flr-ide-assets`)**:
   - `cargo test --manifest-path ide/Cargo.toml -p flr-ide-assets` (pixel flood-fill/mirror/undo tests, `blockstates/*.json` & recipe/loot/lang JSON round-trips, `toml_edit` preservation of `[package.metadata.fabric]`, `SdkIndex` search & `inspect_jar` report verification against a built `showcase-mod` JAR).

7. **Milestone 6 (`flr-ide-debugger` & Full IDE Workspace)**:
   - `cargo test --manifest-path ide/Cargo.toml --workspace` (including DAP protocol framing/state machine tests and JDWP packet serialization tests).
   - `cargo clippy --manifest-path ide/Cargo.toml --workspace --all-targets`.

### Manual Verification (Linux Desktop Session)

1. Launch `cargo run --manifest-path ide/Cargo.toml -p flr-ide-app` in the active Wayland/X11 session and open `examples/showcase-mod` and `examples/create-rs-test`.
2. Switch across all 5 Dock perspectives (`Modding`, `3D Studio`, `Blueprints`, `Assets & Data`, `Run & Debug`) and verify panel docking, Command Palette (`Ctrl+Shift+P`), and PTY terminal responsiveness.
3. Open `examples/showcase-mod/src/lib.rs`, verify live `rust-analyzer` diagnostics/inlay hints, and trigger `.flridx` autocompletion inside `#[mixin(...)]` and `bind_class!(...)`.
4. Open `examples/create-rs-test/assets/create/models/block/cogwheel.json` in the 3D Sandbox, test Orbit/Pan/Gizmos, edit a `VoxelShape` box, and inspect generated `VoxelShape::box_shape` code; paint a pixel in the 2D Texture Editor and confirm live update in the 3D Viewport.
5. Build a small Blueprint graph (`OnServerStarted` → `SendMessage`), save to `src/generated/`, introduce an intentional type mismatch to confirm the error badge appears directly on the graph node.
6. Run `Build + Deploy + Start Test_server` against `./Test_server`, trigger a 1-click Hot-Reload, and test attaching `lldb-dap` (if installed) to hit a breakpoint in Rust code.
