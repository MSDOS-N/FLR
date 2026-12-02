//! Blueprint-generated & VoxelShape-generated Rust module exercised by IDE codegen & live LSP.

use fabric_rs::prelude::*;

/// Registers Blueprint-authored items & logs startup telemetry.
pub fn init_reactor_blueprint(ctx: &mut JvmContext<'_>) -> Result<(), FabricError> {
    let _plasma_ingot = Registry::register_item(
        ctx,
        &id!("ide_full_test", "plasma_ingot"),
        ItemProperties::new().stacks_to(64).rarity(Rarity::Rare),
    )?;
    crate::custom_nodes::spawn_reactor_burst(ctx)?;
    Ok(())
}

/// Box collider bounds matching `assets/ide_full_test/models/block/fusion_core.json`.
pub fn fusion_core_voxel_bounds() -> [(f32, f32, f32, f32, f32, f32); 3] {
    [
        (2.0, 0.0, 2.0, 14.0, 4.0, 14.0),
        (4.0, 4.0, 4.0, 12.0, 12.0, 12.0),
        (3.0, 12.0, 3.0, 13.0, 15.0, 13.0),
    ]
}
