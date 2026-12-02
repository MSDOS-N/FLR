# Modding API Guide (`fabric-rs-sdk` / `fabric_rs`)

Import the complete SDK prelude in your mod crate:

```rust
use fabric_rs::prelude::*;
```

---

## 1. Runtime & JNI Lifecycle (`JvmContext`, `GlobalObject`, `FabricError`)

Every Rust entrypoint and callback receives a mutable frame-scoped [`JvmContext<'local>`](../crates/fabric-rs/src/runtime.rs):

- **Runtime inspection**:
  - `ctx.env_type() -> EnvType` (`EnvType::Client` or `EnvType::Server`)
  - `ctx.mc_version() -> &'static str`
- **Class/method helpers**:
  - `ctx.find_class(internal_name)` — automatically remaps `named` → `intermediary` when running on obfuscated MC `<= 1.21.11`, and caches loaded `JClass` references in `GlobalRef`.
  - `ctx.with_local_frame(cap, |c| ...)` — isolates short-lived JNI local references inside tight loops/ticks.
  - `ctx.new_string(s)`, `ctx.get_string(&obj)`, `ctx.call_to_string(&obj)`
- **Persisting Java objects across callbacks/ticks**:
  Local wrappers borrow `'local`. Call `ctx.persist(&wrapper)` to obtain a thread-safe, `'static` [`GlobalObject<T>`](../crates/fabric-rs/src/runtime.rs) backed by `jni::objects::GlobalRef`:

  ```rust
  let gem_item = Registry::register_item(ctx, &id!("my_mod", "gem"), ItemProperties::new())?;
  let gem_global: GlobalObject<Item<'static>> = ctx.persist(&gem_item)?;

  CreativeModeTabEvents::modify_output(ctx, &CreativeTabs::ingredients(), move |c, out| {
      let item: Item<'_> = gem_global.borrow(c)?;
      out.accept_item(c, &item)?;
      Ok(())
  })?;
  ```

- **FFI Error & Panic Safety**:
  Returning `Result<(), FabricError>` (or `Result<JObject, FabricError>`) runs inside `panic_guard::catch_and_throw_*`, which converts both `Err(FabricError)` and Rust panics cleanly into Java `RuntimeException` instead of unwinding across JNI.

---

## 2. Entrypoints

Declare Fabric initializers directly as top-level functions:

| Attribute | Fabric Entrypoint Key | Method Implemented on `RustBootstrap` |
| :--- | :--- | :--- |
| `#[mod_init]` | `"main"` | `ModInitializer.onInitialize()` |
| `#[client_init]` | `"client"` | `ClientModInitializer.onInitializeClient()` |
| `#[server_init]` | `"server"` | `DedicatedServerModInitializer.onInitializeServer()` |
| `#[pre_launch]` | `"preLaunch"` | `PreLaunchEntrypoint.onPreLaunch()` |
| `#[entrypoint("custom")]` | `"custom"` | Any custom entrypoint key in `fabric.mod.json` |

Functions can return either `()` or `Result<(), FabricError>`. Notice `cargo-fabric` also registers `preLaunch` on `RustBootstrap` automatically so your native library loads early.

---

## 3. Identifiers, Text & Core Types (`api::base`)

- **`id!` macro**:
  - `id!("my_mod", "my_item")` or `id!("my_mod:my_item")` → `Identifier::new("my_mod", "my_item")`
  - `id!("stone")` → `Identifier::vanilla("stone")`
- **`Identifier`**: Version-adaptive wrapper handling `net.minecraft.resources.Identifier` (`26.x+`) and `ResourceLocation` (`<= 1.21.11`).
- **`Component`**: Text components (`Component::literal(ctx, "...")`, `Component::translatable(ctx, "...")`).
- **`ResourceKey`**, **`TagKey`**, boxing helpers (`box_bool`, `box_int`, `box_long`, `box_float`, `unbox_*`).

---

## 4. Registries & Block Entities (`api::registry`, `api::block_entity`, `api::item_group`)

- **`BuiltInRegistries`**: `item`, `block`, `block_entity_type`, `entity_type`, `fluid`, `sound_event`, `particle_type`, `menu`.
- **`Registry`**:
  - `Registry::register_item(ctx, &id, ItemProperties::new().stacks_to(64).rarity(Rarity::Rare))`
  - `Registry::register_custom_block_with_item(ctx, &id, my_block_mod::JAVA_CLASS, BlockProperties::new()..., ItemProperties::new()...)`
  - `Registry::get_block`, `Registry::get_item`, `get_vanilla_item(ctx, "iron_ingot")`
  - **`SoundEvent`**: vanilla & custom sound lookup/registration (supporting `Holder<SoundEvent>` differences where needed).
- **`CreativeModeTabEvents`**:
  Adapts to Fabric API `26.3+` (`CreativeModeTabEvents`) and legacy `ItemGroupEvents` (`1.20.x–1.21.x`), with `CreativeTabs::building_blocks()`, `ingredients()`, `functional_blocks()`, `redstone_blocks()`, `tools_and_utilities()`, etc.
- **`FabricBlockEntityTypeBuilder` & Storage Serialization**:
  Register `BlockEntityType<T>` with factory instances and serialize block entity state via `ValueInput` / `ValueOutput` (`1.21.6+` / `26.3+`) or `BlockEntityHelpers` / NBT.

---

## 5. World, Blocks, Items & NBT (`api::world`, `api::nbt`, `api::entity`)

- Geometry & orientation: `Axis`, `Direction`, `BlockPos`, `VoxelShape`, `InteractionHand`, `InteractionResult`.
- Block & world state: `BlockState`, `BlockStateProperties`, `StateDefinitionBuilder`, `FluidState`, `BlockPlaceContext`, `UseOnContext`, `BlockHitResult`.
- Levels & items: `Level`, `ServerLevel`, `ItemStack`, `ItemEntity`.
- Entities & players: `Entity`, `LivingEntity`, `Player`, `ServerPlayer`, `EntityType`, `EntityAttributeRegistry`.
- NBT: `CompoundTag`, `ListTag` (handles `getIntOr` on `1.21.5+`/`26.3+` with automatic fallback to `getInt` on older versions).

---

## 6. Fabric Events & Dynamic JVM Proxies (`api::event`, `events`)

Built-in Fabric event helpers:
- `ServerLifecycleEvents` (`on_server_starting`, `on_server_started`, `on_server_stopping`, `on_server_stopped`)
- `ServerTickEvents` (`on_start_tick`, `on_end_tick`, world ticks)
- `ClientLifecycleEvents`, `ClientTickEvents`, `CommonLifecycleEvents`
- `AttackBlockCallback`, `AttackEntityCallback`, `PlayerBlockBreakEvents`
- `ServerEntityEvents`, `ServerChunkEvents`, `ServerBlockEntityEvents`

For any Fabric or mod event interface not wrapped yet, use **`register_fabric_event`** or **`create_dynamic_proxy`** backed by `NativeBridge.class`:

```rust
let proxy = create_dynamic_proxy(
    &mut ctx.env,
    "java/lang/Runnable",
    void_closure(|_env, _args| {
        println!("Invoked from Java via NativeBridge!");
        Ok(())
    }),
)?;
```

---

## 7. Commands, Networking, GUI, Data & Client APIs

- **Commands (`api::command`)**: Full Brigadier DSL via `CommandRegistrationCallback::register`, `literal`, `argument`, argument types (`word`, `string`, `greedy_string`, `integer`, `integer_min`, `integer_range`, `long_arg`, `float_arg`, `double_arg`, `bool_arg`, `block_pos`, `entity_arg`, `identifier_arg`), `ArgumentBuilderExt` (`.then(...)`, `.executes(...)`, `.requires(...)`), `CommandContext`, `CommandSourceStack`.
- **Networking (`api::network`)**: `FriendlyByteBuf`, `PayloadTypeRegistry`, `PacketSender`, `ServerPlayNetworking`, `ClientPlayNetworking`, `ServerPlayConnectionEvents`, `ClientPlayConnectionEvents`, `PlayerLookup`.
- **GUI (`api::gui`)**: `Slot`, `AbstractContainerMenu`, `MenuProvider::simple`, `ExtendedMenuType`, `Screen`, `ScreenEvents` (`before_init`, `after_init`, `before_render`, `after_render`, `remove`), and `ServerPlayer::open_menu`.
- **Data (`api::data`)**: `AttachmentRegistry` / `AttachmentType`, `Permissions::check` (LuckPerms API + cross-version vanilla `CommandSourceStack` fallback), `ItemStorage`, `FluidStorage`, `BlockApiLookup`, `Storage`, `StorageView`, `LootTableEvents::modify` (`v2`/`v3`), and `ResourceLoader::register_reload_listener`.
- **Worldgen (`api::worldgen`)**: `BiomeModifications` (`add_feature`, `add_spawn`), `BiomeSelector`, `DecorationStep`.
- **Entities, Effects & Particles (`api::entity`, `api::registry`, `api::world`)**: `EntityTypeBuilder`, `MobCategory`, `Mob`, `PathfinderMob`, `GoalSelector`, `Goal`, `MobEffect`, `MobEffectInstance`, `Potion`, `Enchantment`, `RecipeType`, `RecipeSerializer`, `LivingEntity::add_effect`, `ParticleTypes`, `Level::add_particle`, `ServerLevel::send_particles`.
- **Client (`api::client`)**: `MinecraftClient`, `BlockEntityRendererRegistry`, `EntityRendererRegistry`, `ModelLoadingPluginHelper`, `PoseStack`, `BakedQuadSpec`, `BlockColorRegistry` (`1.20.x–1.21.11` & `26.3+`), `ItemTooltipCallback`, `KeyMapping`, `RenderHelpers` (`fill_rect`, `draw_text`, `no_overlay`, and `26.3+`-guarded helpers), `SpriteInfo`. See [Version Compatibility Matrix](compatibility-matrix.md).
