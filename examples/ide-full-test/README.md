# IDE Full Test Mod (`ide_full_test`)

Standalone FLR mod created to exercise every subsystem of **FLR Studio IDE**:

- **Code & LSP**: `src/lib.rs`, `src/custom_nodes.rs`, `src/generated/mod.rs` with `#[mod_init]`, `#[client_init]`, `#[server_init]`, `#[subclass]`, `#[mixin]`, `bind_class!`, and `id!`.
- **Visual Scripting (Blueprints)**: `blueprints/reactor_logic.flrgraph` + `@flr_node` discovery in `src/custom_nodes.rs`.
- **3D Studio & Voxel Collider**: `assets/ide_full_test/models/block/fusion_core.json`, `assets/ide_full_test/models/item/plasma_ingot.json`, `models/blockbench/drone.bbmodel`, `data/ide_full_test/structures/test_shrine.nbt`.
- **Pixel Editor**: `assets/ide_full_test/textures/block/fusion_core.png` and `textures/item/plasma_ingot.png`.
- **Datapack & Localization**: `blockstates/fusion_core.json`, `items/fusion_core.json`, `recipe/fusion_core.json`, `loot_table/blocks/fusion_core.json`, `lang/en_us.json`, `lang/ru_ru.json` (intentionally missing one key for IDE audit testing).
- **Manifest & Shaders**: `Cargo.toml` (`[package.metadata.fabric]`) and `shaders/custom_glow.wgsl`.
