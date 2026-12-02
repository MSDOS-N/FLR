# FLR Studio IDE — Session Handoff Checkpoint

> Этот файл создан для мгновенного продолжения работы в новой сессии после переустановки ОС (CachyOS).
> Полный архитектурный план находится рядом в `IDE_PLAN.md`.

---

## 1. Утверждённые решения (из `/grill-me` и `/plan`)

1. **Назначение IDE:** Специализированная IDE для разработки модов Minecraft Fabric на **FLR v2** (`fabric-rs-sdk` + `cargo-fabric` + `.flr/sdk.flridx`).
2. **GPUI-стек и 3D-рендер:** `gpui-kit = "0.12"` (`gpui-pre = "0.3.15"`, `gpui-component = "0.12.0"`, `DockArea`, `EditorState`, `tree-sitter-*`) + встроенный 3D-движок на `wgpu = "30"` (offscreen render target + `R32Uint` picking ID buffer → `gpui::RenderImage`).
3. **3D-песочница (`flr-ide-viewport3d`):** Модели (`models/*.json`, `.bbmodel`, `blockstates/*.json`, `.obj`/`.gltf`), многоблочные сцены/схематики (`.nbt`), гизмо, визуальный редактор `VoxelShape` с генерацией Rust-кода (`VoxelShape::box_shape`), keyframe-анимации и предпросмотр частиц/WGSL-шейдеров.
4. **Редактор кода + `rust-analyzer` (`flr-ide-editor`):** Полный JSON-RPC LSP-клиент `rust-analyzer` + FLR-интеллект поверх `.flridx` (подсказки и быстрые проверки Java-классов/методов/дескрипторов в `#[mixin]`, `#[subclass]`, `#[override_method]`, `#[access_widener]`, `bind_class!`, `id!`, а также `rust-analyzer/expandMacro`).
5. **Визуальный редактор кода (`flr-ide-graph`):** Blueprints-подход (`.flrgraph` → `src/generated/*.rs`) с `GraphSourceMap` для обратного маппинга диагностик `rust-analyzer` на конкретные ноды, плюс `@flr_node` / кастомные Rust-ноды.
6. **Дополнительные подсистемы:**
   - Панель FLR Toolchain и Live Runner (`flr-ide-toolchain`, `runner_panel.rs`)
   - SDK & Bytecode Inspector (`flr-ide-assets/src/sdk_browser.rs`)
   - Редакторы ассетов/датапаков и 2D-пиксельный редактор с live-синком в 3D (`flr-ide-assets`)
   - Мультипанельный `DockArea`, PTY-терминал (`flr-ide-terminal`), Git (`git2`), глобальный поиск, Undo/Redo, Command Palette (`flr-ide-core`, `flr-ide-app`)
   - Нативный и JVM-отладчик (`flr-ide-debugger`: `lldb-dap` DAP + JDWP + телеметрия)
7. **Структура workspace:** Вложенный workspace в `ide/` (добавлен в `exclude` корневого `Cargo.toml`) + библиотечный API `[lib]` в `crates/cargo-fabric`.
8. **Целевые ОС:** Кроссплатформенно (`Linux Wayland/X11`, `Windows`, `macOS`), первичная верификация на Linux.

---

## 2. Что уже реализовано на диске

### Корневой workspace (Milestone 0)
- `Cargo.toml` — `"ide"` добавлен в `exclude`.
- `crates/fabric-rs-core/src/query.rs` (+ `lib.rs`) — выделены `levenshtein`, `suggest_similar`, `is_mc_or_fabric_class`, `search_classes`, `collect_hierarchy_methods`, `collect_hierarchy_fields`; `crates/fabric-rs-macros/src/validate.rs` переведён на них.
- `crates/cargo-fabric/Cargo.toml` + `src/lib.rs` — добавлен `[lib]` `cargo_fabric` с `ToolchainEvent`, `ToolchainReporter`, `CliReporter`, `NullReporter`, `ChannelReporter`, `InspectReport`, `inspect_jar`, `sync_project`, `build_project`, `deploy_project`, `create_new_mod`, `generate_bindings`, `watch_project` и поддержкой `cancel_flag`. `builder.rs`, `jar_packager.rs`, `toolchain.rs`, `watcher.rs`, `main.rs` обновлены.
- `crates/fabric-rs/src/hot_reload.rs` (+ тест в `crates/fabric-rs/tests/runtime_safety_tests.rs`) — добавлены `HotReloadTelemetry`, `HotReloadVTableV2` (`HOT_RELOAD_ABI_VERSION_V2 = 2`) и `HotReloadSessionV2` с обратной совместимостью для v1.

### Nested IDE workspace (`ide/`)
- `ide/Cargo.toml` — workspace из 9 крейтов:
  - `ide/crates/flr-ide-core/src/{lib,paths,project,undo,settings,search,git}.rs`
  - `ide/crates/flr-ide-toolchain/src/{lib,bridge,log_parser,runner}.rs`
  - `ide/crates/flr-ide-terminal/src/{lib,pty,view}.rs`
  - `ide/crates/flr-ide-editor/src/{lib,lsp_client,flr_assist,lsp_providers,editor_panel}.rs`
  - `ide/crates/flr-ide-viewport3d/src/{lib,camera,gizmos,scene,timeline,vfx,voxel_codegen,renderer,view}.rs` и `formats/{mod,mc_json,bbmodel,mesh_io,nbt_schematic}.rs`
  - `ide/crates/flr-ide-graph/src/{lib,model,palette,codegen,diagnostics,canvas}.rs`
  - `ide/crates/flr-ide-assets/src/{lib,pixel_editor,datapack_editors,manifest_editor,sdk_browser}.rs`
  - `ide/crates/flr-ide-debugger/src/{lib,dap_client,jdwp_client,telemetry,view}.rs`
  - `ide/crates/flr-ide-app/src/{main,shell,dock_panel,explorer,runner_panel,code_view,problems,palette}.rs`

---

## 3. Проверенные команды (до очистки `target/`)

- `cargo test --workspace` (корень `FLR_v2`) — **прошёл** (все тесты в `cargo-fabric`, `fabric-rs-codegen`, `fabric-rs-core`, `fabric-rs-sdk`, включая новые тесты `query` и `hot_reload_session_v2_supports_v1_and_v2_telemetry`).
- `cargo test --manifest-path ide/Cargo.toml -p flr-ide-core -p flr-ide-toolchain -p flr-ide-terminal` — **прошёл** (`3 + 1 + 1` тестов).
- `cargo test --manifest-path ide/Cargo.toml -p flr-ide-editor -p flr-ide-terminal` — **прошёл** (`2 + 1` тестов).
- `cargo test --manifest-path ide/Cargo.toml -p flr-ide-viewport3d -p flr-ide-graph` — **прошёл** (`4 + 1` тестов, включая реальный offscreen Vulkan-рендер и GPU picking `R32Uint`).
- `cargo check --manifest-path ide/Cargo.toml --workspace` — **прошёл** без ошибок после финальных правок `shell.rs` и `runner_panel.rs`.
- `cargo test --manifest-path ide/Cargo.toml --workspace` — **прерван пользователем** перед очисткой папок `target/` для переустановки ОС (именно на этом шаге остановились).
- **Примечание:** перед переносом на флешку были удалены все сборочные папки `target/` (`target`, `ide/target`, `examples/*/target`).

---

## 4. С чего продолжить сразу после переустановки CachyOS

### Окружение на свежей CachyOS
Убедиться, что установлены:
- `rustup` + `rust-analyzer` + `rustfmt`
- Vulkan (`vulkan-icd-loader` + драйвер GPU), `wayland`, `libxcb`, `libxkbcommon`, `freetype2`, `fontconfig`, `openssl`, `pkgconf`
- JDK 21+ (и JDK 25 для `Test_server` MC 26.3), опционально `lldb` (`lldb-dap`)

### Следующие шаги работы
1. Прогнать полный набор тестов:
   - `cargo test --workspace`
   - `cargo test --manifest-path ide/Cargo.toml --workspace`
   - `cargo clippy --manifest-path ide/Cargo.toml --workspace --all-targets`
2. Запустить GUI и проверить все 5 перспектив на `examples/showcase-mod` и `examples/create-rs-test`:
   - `cargo run --manifest-path ide/Cargo.toml -p flr-ide-app`
3. Доуглубить оставшиеся интерактивные детали из `IDE_PLAN.md`, которые сейчас в базовом виде в UI:
   - Интерактивные gizmos (Translate/Rotate/Scale/Box-Resize перетаскиванием по осям) + панель UV-развёртки и UI таймлайна анимации/WGSL-редактора в `Viewport3dView`.
   - Интерактивное соединение пинов (drag-wire) и редактирование свойств нод прямо в `BlueprintGraphView` + запись `src/generated/*.rs` из UI.
   - GPUI-вкладки для `datapack_editors` (рецепты, лут-таблицы, `blockstates/*.json`, `lang/*.json`) и `UndoStack` интеграция в `FlrStudioShell` + горячие клавиши (`Ctrl+S`, `Ctrl+B`, `F5`, `Ctrl+Shift+P`).
   - Тесты интеграции `rust-analyzer` на `examples/showcase-mod` и проверка подключения `lldb-dap` / JDWP к `Test_server`.
4. После полной проверки создать итоговый walkthrough.

### Промпт для старта нового чата
> Прочитай `HANDOFF.md` и `IDE_PLAN.md` и продолжи реализацию IDE с того места, на котором мы остановились (шаг 1: прогон тестов после переустановки ОС, запуск `flr-ide-app` и доработка интерактивных деталей по плану).
