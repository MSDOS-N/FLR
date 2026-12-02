//! Custom Blueprint `@flr_node` functions discovered automatically by FLR Blueprint Studio.

use fabric_rs::prelude::*;

/// @flr_node
pub fn spawn_reactor_burst(ctx: &mut JvmContext<'_>) -> Result<(), FabricError> {
    let _ = Registry::register_item(
        ctx,
        &id!("ide_full_test", "reactor_spark"),
        ItemProperties::new().stacks_to(16).rarity(Rarity::Epic),
    )?;
    Ok(())
}

/// @flr_node
pub fn log_diagnostic_pulse(_ctx: &mut JvmContext<'_>) -> Result<(), FabricError> {
    Ok(())
}
