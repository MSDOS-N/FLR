# Version Compatibility Matrix (`FLR_v2 0.3.0`)

FLR v2 compiles a single Rust mod crate into native shared libraries (`cdylib`) and runtime-adaptive JVM bytecode supporting both **Intermediary-obfuscated** (`1.20.1 – 1.21.11`) and **unobfuscated** (`26.x+`) Minecraft releases.

---

## 1. Minecraft & Java Bytecode Support

| Minecraft Version Range | Mappings / Obfuscation | Classfile Target | Minimum Runtime JDK | Support Level |
| :--- | :--- | :--- | :--- | :--- |
| **`26.1+`, `26.3+`, `26.x-snapshot-*`** | Unobfuscated official Mojmap | Java 21 (major `65`) | JDK **25+** | Full high-level `fabric_rs::api` + Mixin + Subclass + `bind_class!` |
| **`1.20.5 – 1.21.11`, `24w14a+`, `25w*`** | Intermediary <-> Mojmap (`FLRMAP02`) | Java 21 (major `65`) | JDK **21+** | Full high-level `fabric_rs::api` + Mixin + Subclass + `bind_class!` |
| **`1.20.1 – 1.20.4`, `23w*`** | Intermediary <-> Mojmap (`FLRMAP02`) | Java 17 (major `61`) | JDK **17+** (or 21) | Full high-level `fabric_rs::api` + Mixin + Subclass + `bind_class!` |
| **`1.17 – 1.19.4`** | Intermediary <-> Mojmap (`FLRMAP02`) | Java 16 / 17 | JDK **16/17** | Low-level JNI, Mixin, `#[subclass]`, `bind_class!` (`fabric_rs::api` wrappers are unsupported; checked via `is_wrapper_supported_mc_version`) |
| **`<= 1.16.5`** | Intermediary <-> Mojmap | Java 8 (major `52`) | JDK **8+** | Low-level JNI & `NativeBridge` without Java 9+ `Cleaner` |

---

## 2. Adaptive `fabric_rs::api` Subsystems Across `1.20.1 – 26.3+`

| Subsystem / API | `1.20.1 – 1.20.4` | `1.20.5 – 1.21.11` | `26.3+` | Notes |
| :--- | :--- | :--- | :--- | :--- |
| `Identifier` | `ResourceLocation(String, String)` | `ResourceLocation.fromNamespaceAndPath` | `Identifier.fromNamespaceAndPath` | Auto-remapped + cached |
| `ItemProperties` / Tabs | `FabricItemSettings` + `ItemGroupEvents` | `Item.Properties` + `ItemGroupEvents` | `Item.Properties` + `CreativeModeTabEvents` | Automatic |
| `Permissions::check` | LuckPerms API -> fallback `SharedSuggestionProvider.hasPermission(I)` | LuckPerms API -> fallback `hasPermission(I)` | LuckPerms API -> fallback `CommandSourceStack.permissions()` | Caches `OnceLock<bool>` |
| `LootTableEvents::modify` | `fabric-loot-api-v2` | `fabric-loot-api-v3` | `fabric-loot-api-v3` | Unified `LootTableModifyContext` |
| `ResourceLoader` | `ResourceManagerHelper` | `ResourceManagerHelper` | `ResourceLoader` + `ResourceManagerReloadListener` | `NativeBridge` forwards `default` methods on Java 16+ |
| `EntityTypeBuilder::build` | `build(String)` | `build(String)` / `build(ResourceKey)` (`1.21.2+`) | `build(ResourceKey)` | Auto-adapted |
| `MobEffectInstance::new` | `new(MobEffect, ...)` | `new(Holder<MobEffect>, ...)` | `new(Holder<MobEffect>, ...)` | Uses `Registry.wrapAsHolder` |
| `ServerTickEvents` / `ClientTickEvents` | `*_WORLD_TICK` | `*_WORLD_TICK` | `*_LEVEL_TICK` / `*_WORLD_TICK` fallback | Unified helpers |
| `ScreenEvents::{before,after}_render` | `beforeRender` / `afterRender` | `beforeRender` / `afterRender` | `beforeExtract` / `afterExtract` | Unified `reg_render_event` |
| `BlockColorRegistry::register` | `ColorProviderRegistry.BLOCK` | `ColorProviderRegistry.BLOCK` | `BlockColorRegistry` + `BlockTintsFactory` | `register_item` returns `UnsupportedVersion` on `1.21.4+`/`26.3+` |
| `RenderHelpers::{fill_rect, draw_text, no_overlay}` | `GuiGraphics` | `GuiGraphics` | `GuiGraphicsExtractor` | Works across `1.20.1 – 26.3+` |
| `RenderHelpers::{cutout_moving_block, submit_block_model, extract_base_render_state, new_item_stack_render_state, update_item_render_state, build_simple_model_parts_list}` | Returns `Err(UnsupportedVersion)` | Returns `Err(UnsupportedVersion)` | Supported | Explicitly documented `26.3+`-only rendering APIs |
| `BuiltInRegistries::enchantment` | Supported (`BuiltInRegistries.ENCHANTMENT`) | Returns `Err(UnsupportedVersion)` (`1.21+`) | Returns `Err(UnsupportedVersion)` | Data-driven registry on `1.21+` |

---

## 3. Distribution Modes (`source_fallback`)

| Mode | Loader Class | JAR Contents | Intended Audience |
| :--- | :--- | :--- | :--- |
| `"none"` *(default in `0.3.0`)* | `FlrThinLoader` | Precompiled natives (`--fat-jar`) + `.class` handlers | End players (`UnsatisfiedLinkError` if host platform missing) |
| `"thin"` | `FlrRuntimeLoader` | Mod crate source bundled under `META-INF/flr-src/` | Players with Rust + internet fallback |
| `"self-contained"` | `FlrRuntimeLoader` | Mod crate + vendored `.flr-deps/` + `.flr/sdk.flridx` | Offline/exotic architecture compilation fallback |

---

## 4. Safe JNI Borrowing & Typed Macro Hooks (`0.3.0`)

- **Frame-bound borrows**: use `ctx.borrow::<Type>(&args[i])` or `McObject::borrow_from(&obj)` (`Borrowed<'b, 'local, T>`, backed by `ManuallyDrop<T>`) instead of manual `JObject::from_raw` + `std::mem::forget`.
- **Typed hook parameters**: `#[override_method]` and `#[mixin]` hooks accept either legacy `(ctx, this, args: &[JObject])` or typed arguments (`bool`, `i32`, `f32`, `String`, `&BlockState<'local>`, etc.) checked against the JVM descriptor at compile time.
- **Matching `'local` lifetimes**: when a typed hook calls methods requiring `&mut JvmContext<'local>` alongside wrapper parameters (e.g., `pos.coords(ctx)?`), declare a shared lifetime parameter `<'local>` on the function signature (`fn hook<'local>(ctx: &mut JvmContext<'local>, ..., pos: &BlockPos<'local>)`).
- **Cross-version hooks**: add `optional = true` (or `validate = false`) on version-specific `#[override_method]` / `#[inject]` attributes such as pre-`1.20.5` `use` vs `1.20.5+` `useWithoutItem`.
- **Diagnostics**: set `FLR_DEBUG=1` to log cleared JVM fallback exceptions, `FLR_BFS_MAX_TYPES` (default `256`) to tune tree-shaker/BFS mapping depth, and `FLR_STRICT_VALIDATE=1` during standalone `cargo check` to enforce `.flridx` verification.
