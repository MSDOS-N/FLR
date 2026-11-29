use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use fabric_rs::jni::objects::JObject;
use fabric_rs::prelude::*;

static STARTED_FLAG: AtomicBool = AtomicBool::new(false);
static TICK_COUNT: AtomicU64 = AtomicU64::new(0);

// Direct bind_class! usage against unobfuscated MC 26.3 classes indexed into .flridx
bind_class!("net.minecraft.SharedConstants" as McSharedConstants);

#[subclass(
    extends = "net.minecraft.world.level.block.Block",
    name = "RustReactorBlock",
    constructors = ["(Lnet/minecraft/world/level/block/state/BlockBehaviour$Properties;)V"],
    has_handle = false
)]
pub mod rust_reactor_block {
    use super::*;

    fn notify_activation<'local>(
        ctx: &mut JvmContext<'local>,
        level_obj: &JObject<'local>,
        player_obj: &JObject<'local>,
    ) -> Result<JObject<'local>, FabricError> {
        let level = Level::from_jobject(unsafe { JObject::from_raw(level_obj.as_raw()) });
        let is_client = level.is_client_side(ctx)?;
        std::mem::forget(level);
        if !is_client {
            let player = Player::from_jobject(unsafe { JObject::from_raw(player_obj.as_raw()) });
            let _ = player.send_message(ctx, "[RustReactorBlock] Activated from Rust subclass!");
            std::mem::forget(player);
        }
        InteractionResult::Success.to_java(ctx)
    }

    // MC 1.20.5+ / 26.3+ block activation hook
    #[override_method(
        name = "useWithoutItem",
        desc = "(Lnet/minecraft/world/level/block/state/BlockState;Lnet/minecraft/world/level/Level;Lnet/minecraft/core/BlockPos;Lnet/minecraft/world/entity/player/Player;Lnet/minecraft/world/phys/BlockHitResult;)Lnet/minecraft/world/InteractionResult;"
    )]
    pub fn on_use<'local>(
        ctx: &mut JvmContext<'local>,
        _this: JObject<'local>,
        args: &[JObject<'local>],
    ) -> Result<JObject<'local>, FabricError> {
        notify_activation(ctx, &args[1], &args[3])
    }

    // MC 1.20.1 - 1.20.4 block activation hook
    #[override_method(
        name = "use",
        desc = "(Lnet/minecraft/world/level/block/state/BlockState;Lnet/minecraft/world/level/Level;Lnet/minecraft/core/BlockPos;Lnet/minecraft/world/entity/player/Player;Lnet/minecraft/world/InteractionHand;Lnet/minecraft/world/phys/BlockHitResult;)Lnet/minecraft/world/InteractionResult;"
    )]
    pub fn on_use_legacy<'local>(
        ctx: &mut JvmContext<'local>,
        _this: JObject<'local>,
        args: &[JObject<'local>],
    ) -> Result<JObject<'local>, FabricError> {
        notify_activation(ctx, &args[1], &args[3])
    }
}

#[mixin(
    target = "net.minecraft.world.entity.LivingEntity",
    priority = 1000,
    side = "common",
    remap = false
)]
pub mod living_entity_mixin {
    use super::*;

    #[inject(method = "jumpFromGround()V", at = "HEAD", cancellable = true)]
    pub fn on_jump<'local>(
        _ctx: &mut JvmContext<'local>,
        _this: JObject<'local>,
        _ci: CallbackInfo<'local>,
    ) {
        // Intercepted cleanly via MixinTrampolines
    }
}

#[mod_init]
pub fn on_init(ctx: &mut JvmContext<'_>) -> Result<(), FabricError> {
    println!(
        "[showcase-mod] Common init! mc_version={}, env={:?}",
        ctx.mc_version(),
        ctx.env_type()
    );

    // 1. Register custom Item
    let gem_id = id!("showcase_mod", "rust_gem");
    let gem_item = Registry::register_item(
        ctx,
        &gem_id,
        ItemProperties::new().stacks_to(64).rarity(Rarity::Rare),
    )?;
    let gem_global = ctx.persist(&gem_item)?;

    // 2. Register custom Subclass Block + BlockItem
    let block_id = id!("showcase_mod", "rust_reactor");
    let (_reactor_block, reactor_item) = Registry::register_custom_block_with_item(
        ctx,
        &block_id,
        rust_reactor_block::JAVA_CLASS,
        BlockProperties::new()
            .strength(3.0, 6.0)
            .requires_correct_tool(),
        ItemProperties::new().stacks_to(64),
    )?;
    let reactor_item_global = ctx.persist(&reactor_item)?;

    // 3. Add both items to Creative Mode Tab (adapts CreativeModeTabEvents on 26.3+)
    CreativeModeTabEvents::modify_output(ctx, &CreativeTabs::building_blocks(), move |c, out| {
        let gem: Item<'_> = gem_global.borrow(c)?;
        out.accept_item(c, &gem)?;
        let bi: BlockItem<'_> = reactor_item_global.borrow(c)?;
        out.accept_item(c, &bi.as_item())?;
        Ok(())
    })?;

    // 4. Register Fabric Lifecycle & Tick Events
    ServerLifecycleEvents::on_server_started(ctx, |c, server| {
        STARTED_FLAG.store(true, Ordering::SeqCst);
        let ver = server.get_server_version(c)?;
        println!("[showcase-mod] ServerLifecycleEvents.SERVER_STARTED! Server version: {ver}");
        Ok(())
    })?;

    ServerTickEvents::on_end_tick(ctx, |_c, _server| {
        let prev = TICK_COUNT.fetch_add(1, Ordering::SeqCst);
        if prev == 0 {
            println!("[showcase-mod] First ServerTickEvents.END_SERVER_TICK received in Rust!");
        }
        Ok(())
    })?;

    // 5. Register Brigadier Commands
    CommandRegistrationCallback::register(ctx, |c, dispatcher, _build_ctx, _sel| {
        let ping_cmd = literal(c, "ping")?.executes(c, |cc, cmd_ctx| {
            let src = cmd_ctx.get_source(cc)?;
            let ticks = TICK_COUNT.load(Ordering::SeqCst);
            let msg = format!(
                "[showcase-mod] pong! mc={}, ticks={ticks}",
                cc.mc_version()
            );
            src.send_success(cc, &msg, false)?;
            println!("{msg}");
            Ok(1)
        })?;

        let bind_cmd = literal(c, "bindcheck")?.executes(c, |cc, cmd_ctx| {
            let src = cmd_ctx.get_source(cc)?;
            let cur_ver = McSharedConstants::get_current_version(cc)?;
            let ver_str = cc.call_to_string(&cur_ver)?;
            let msg = format!("[showcase-mod] bind_class!(SharedConstants) -> {ver_str}");
            src.send_success(cc, &msg, false)?;
            println!("{msg}");
            Ok(1)
        })?;

        let all_cmd = literal(c, "all")?.executes(c, |cc, cmd_ctx| {
            let src = cmd_ctx.get_source(cc)?;
            let server = src.get_server(cc)?;
            let overworld = server.overworld(cc)?;

            // Verify custom block registration & world placement (reset to air first for idempotency)
            let air_blk = Registry::get_block(cc, &id!("air"))?;
            let air_state = air_blk.default_block_state(cc)?;
            let pos = BlockPos::new(cc, 0, 120, 0)?;
            let _ = overworld.set_block(cc, &pos, &air_state, 3)?;

            let reactor_id = id!("showcase_mod", "rust_reactor");
            let reactor_blk = Registry::get_block(cc, &reactor_id)?;
            let reactor_state = reactor_blk.default_block_state(cc)?;
            let placed = overworld.set_block(cc, &pos, &reactor_state, 3)?;
            let read_back = overworld.get_block_state(cc, &pos)?;
            let is_air = read_back.is_air(cc)?;

            // Verify custom ItemStack creation & same-item comparison
            let gem_id = id!("showcase_mod", "rust_gem");
            let gem = Registry::get_item(cc, &gem_id)?;
            let stack = ItemStack::new(cc, &gem, 16)?;
            let stack_copy = stack.copy(cc)?;
            let same_stack = ItemStack::is_same_item_same_components(cc, &stack, &stack_copy)?;
            let stack_count = stack.get_count(cc)?;

            // Verify CompoundTag NBT roundtrip & missing-key default behavior
            let nbt = CompoundTag::new(cc)?;
            nbt.put_int(cc, "flr_magic", 42)?;
            nbt.put_string(cc, "flr_lang", "rust")?;
            let magic = nbt.get_int_or(cc, "flr_magic", -1)?;
            let missing_int = nbt.get_int_or(cc, "flr_missing_int", 99)?;
            let lang = nbt.get_string_or(cc, "flr_lang", "")?;
            let missing_str = nbt.get_string_or(cc, "flr_missing_str", "fallback")?;

            // Verify bind_class! SharedConstants
            let cur_ver = McSharedConstants::get_current_version(cc)?;
            let _ = cur_ver;

            if !STARTED_FLAG.load(Ordering::SeqCst)
                || TICK_COUNT.load(Ordering::SeqCst) == 0
                || !placed
                || is_air
                || !same_stack
                || stack_count != 16
                || magic != 42
                || missing_int != 99
                || lang != "rust"
                || missing_str != "fallback"
            {
                let err_msg = format!(
                    "[showcase-mod] CHECK_FAILED started={} ticks={} placed={} is_air={} same_stack={} stack={} magic={} missing_int={} lang={} missing_str={}",
                    STARTED_FLAG.load(Ordering::SeqCst),
                    TICK_COUNT.load(Ordering::SeqCst),
                    placed,
                    is_air,
                    same_stack,
                    stack_count,
                    magic,
                    missing_int,
                    lang,
                    missing_str
                );
                src.send_failure(cc, &err_msg)?;
                println!("{err_msg}");
                return Ok(0);
            }

            let ok_msg = "[showcase-mod] ALL_E2E_CHECKS_PASSED";
            src.send_success(cc, ok_msg, false)?;
            println!("{ok_msg}");
            Ok(1)
        })?;

        let root = literal(c, "flrtest")?
            .then(c, ping_cmd)?
            .then(c, bind_cmd)?
            .then(c, all_cmd)?;
        dispatcher.register(c, root)?;
        Ok(())
    })?;

    // 6. Server Play Connection Event
    ServerPlayConnectionEvents::on_join(ctx, |c, player, _sender, _server| {
        player.send_system_message(c, "[showcase-mod] Welcome! FLR v2 Rust runtime is active.")?;
        Ok(())
    })?;

    Ok(())
}

#[server_init]
pub fn on_server_init(_ctx: &mut JvmContext<'_>) -> Result<(), FabricError> {
    println!("[showcase-mod] DedicatedServerModInitializer fired from Rust!");
    Ok(())
}

#[client_init]
pub fn on_client_init(ctx: &mut JvmContext<'_>) -> Result<(), FabricError> {
    println!("[showcase-mod] ClientModInitializer fired from Rust!");
    ClientLifecycleEvents::on_client_started(ctx, |_c, _client| {
        println!("[showcase-mod] ClientLifecycleEvents.CLIENT_STARTED received in Rust!");
        Ok(())
    })?;
    ItemTooltipCallback::register(ctx, |_c, _stack, _ctx, _lines| Ok(()))?;
    Ok(())
}
