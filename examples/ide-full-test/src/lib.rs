//! Comprehensive FLR Studio IDE test mod exercising entrypoints, subclasses, mixins, `bind_class!`,
//! custom Blueprint nodes, 3D block models, pixel textures, datapacks, localization, and shaders.

use fabric_rs::prelude::*;

pub mod custom_nodes;
pub mod generated;

bind_class!("net.minecraft.SharedConstants" as McSharedConstants);

#[mod_init]
pub fn on_init(ctx: &mut JvmContext<'_>) -> Result<(), FabricError> {
    let (_fusion_core_block, _fusion_core_item) = Registry::register_block_with_item(
        ctx,
        &id!("ide_full_test", "fusion_core"),
        BlockProperties::new().strength(4.0, 8.0),
        ItemProperties::new().rarity(Rarity::Epic),
    )?;

    generated::init_reactor_blueprint(ctx)?;
    Ok(())
}

#[client_init]
pub fn on_client_init(_ctx: &mut JvmContext<'_>) -> Result<(), FabricError> {
    Ok(())
}

#[server_init]
pub fn on_server_init(_ctx: &mut JvmContext<'_>) -> Result<(), FabricError> {
    Ok(())
}

#[subclass(
    extends = "net.minecraft.world.item.Item",
    name = "dev/fabricrs/ide_full_test/ReactorCoreItem",
    constructors = ["(Lnet/minecraft/world/item/Item$Properties;)V"]
)]
pub mod reactor_core_item {
    use super::*;

    #[override_method(
        name = "isFoil",
        desc = "(Lnet/minecraft/world/item/ItemStack;)Z"
    )]
    pub fn is_foil(
        _ctx: &mut JvmContext<'_>,
        _this: &Item<'_>,
        _stack: &ItemStack<'_>,
    ) -> Result<bool, FabricError> {
        Ok(true)
    }
}

#[mixin(target = "net.minecraft.server.MinecraftServer", side = "common")]
pub mod server_tick_hook {
    use super::*;

    #[inject(method = "tickServer", desc = "(Ljava/util/function/BooleanSupplier;)V", at = "HEAD")]
    pub fn on_tick_head(
        _ctx: &mut JvmContext<'_>,
        _this: &MinecraftServer<'_>,
        _ci: &CallbackInfo<'_>,
    ) -> Result<(), FabricError> {
        Ok(())
    }
}
