//! Version-adaptive Rust wrappers for Minecraft and Fabric API subsystems.
//!
//! Every wrapper is a zero-cost `#[repr(transparent)]` view over a frame-local [`jni::objects::JObject`]
//! implementing [`McObject`](crate::McObject), and automatically adapts to both Intermediary-obfuscated
//! (`1.20.x–1.21.x`) and unobfuscated (`26.x+`) Minecraft releases.

/// Resource identifiers (`Identifier` / `ResourceLocation`), text `Component`s, keys, tags, and boxing helpers.
pub mod base;
/// `FabricBlockEntityTypeBuilder`, `ValueInput`, `ValueOutput`, and block-entity NBT/tick helpers.
pub mod block_entity;
/// Client-only APIs: `MinecraftClient`, `BlockEntityRendererRegistry`, models, colors, key mappings, and `PoseStack`.
pub mod client;
/// Brigadier command DSL: `CommandRegistrationCallback`, `literal`, `argument`, and argument types.
pub mod command;
/// Fabric data attachments, permissions (`Permissions::check`), and storage/resource markers.
pub mod data;
/// Entities, living entities, players, server players, and entity attribute registration.
pub mod entity;
/// Lifecycle, tick, combat, and block-break Fabric events backed by dynamic JVM proxies.
pub mod event;
/// Containers, screens, and Fabric `ScreenEvents`.
pub mod gui;
/// Creative mode tabs (`CreativeTabs`, `CreativeModeTabEvents`, `CreativeTabOutput`).
pub mod item_group;
/// `CompoundTag` and `ListTag` NBT wrappers with `1.21.5+` / legacy fallback.
pub mod nbt;
/// Networking buffers, C2S/S2C play payloads, and connection events.
pub mod network;
/// `BuiltInRegistries`, `Registry`, `Block`, `Item`, `BlockItem`, `BlockEntity`, `SoundEvent`, and properties.
pub mod registry;
/// `MinecraftServer` wrapper (overworld, version, tick count).
pub mod server;
/// Coordinates, directions, axes, block states, item stacks, levels, fluids, and voxel shapes.
pub mod world;
/// Worldgen biome selectors and feature/spawn modifications.
pub mod worldgen;

pub use base::{
    box_bool, box_float, box_int, box_long, unbox_bool, unbox_double, unbox_float, unbox_int,
    Component, Identifier, ResourceKey, TagKey, DEFAULT_NAMESPACE,
};
pub use block_entity::{
    BlockEntityHelpers, FabricBlockEntityTypeBuilder, ValueInput, ValueOutput,
};
pub use client::{
    BakedQuadSpec, BlockColorRegistry, BlockEntityRendererRegistry, EntityRendererRegistry,
    ItemTooltipCallback, KeyMapping, MinecraftClient, ModelLoadingPluginHelper, PoseStack,
    RenderHelpers, SpriteInfo,
};
pub use command::{
    argument, block_pos, bool_arg, double_arg, entity_arg, float_arg, greedy_string,
    identifier_arg, integer, integer_min, integer_range, literal, long_arg, string, word,
    ArgumentBuilderExt, CommandBuildContext, CommandContext, CommandDispatcher,
    CommandRegistrationCallback, CommandSelection, CommandSourceStack,
};
pub use data::{
    AttachmentRegistry, AttachmentType, BlockApiLookup, FluidStorage, ItemStorage,
    LootTableEvents, LootTableModifyContext, PackType, Permissions, ResourceLoader, Storage,
    StorageView,
};
pub use entity::{
    Entity, EntityAttributeRegistry, EntityType, EntityTypeBuilder, Goal, GoalSelector,
    LivingEntity, Mob, MobCategory, PathfinderMob, Player, ServerPlayer,
};
pub use event::{
    AttackBlockCallback, AttackEntityCallback, ClientLifecycleEvents, ClientTickEvents,
    CommonLifecycleEvents, PlayerBlockBreakEvents, ServerBlockEntityEvents, ServerChunkEvents,
    ServerEntityEvents, ServerLifecycleEvents, ServerTickEvents,
};
pub use gui::{AbstractContainerMenu, ExtendedMenuType, MenuProvider, Screen, ScreenEvents, Slot};
pub use item_group::{CreativeModeTabEvents, CreativeTabs, FabricCreativeModeTab};
pub use nbt::{CompoundTag, ListTag};
pub use network::{
    ClientPlayConnectionEvents, ClientPlayNetworking, FriendlyByteBuf, PacketSender,
    PayloadTypeRegistry, PlayerLookup, ServerPlayConnectionEvents, ServerPlayNetworking,
};
pub use registry::{
    get_vanilla_item, Block, BlockEntity, BlockEntityType, BlockItem, BlockProperties,
    BuiltInRegistries, Enchantment, Item, ItemProperties, MobEffect, MobEffectInstance, Potion,
    Rarity, RecipeSerializer, RecipeType, Registry, SoundEvent,
};
pub use server::MinecraftServer;
pub use world::{
    Axis, BlockHitResult, BlockPlaceContext, BlockPos, BlockState, BlockStateProperties, Direction,
    FluidState, InteractionHand, InteractionResult, ItemEntity, ItemStack, Level, ParticleTypes,
    ServerLevel, SimpleParticleType, StateDefinitionBuilder, UseOnContext, VoxelShape,
};
pub use worldgen::{BiomeModifications, BiomeSelector, DecorationStep};
