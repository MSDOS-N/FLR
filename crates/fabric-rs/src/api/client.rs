//! Client-only rendering, model loading, key mapping, and tooltip helpers (`EnvType::Client`).

use std::sync::OnceLock;

use jni::objects::{JObject, JValue};
use jni::JNIEnv;

use crate::api::base::{box_int, Identifier};
use crate::api::entity::EntityType;
use crate::api::registry::{Block, BlockEntityType, Item};
use crate::api::world::{Axis, BlockPos, BlockState, Direction, ItemStack, Level};
use crate::error::FabricError;
use crate::events::{create_dynamic_proxy, obj_closure, register_static_fabric_event, void_closure};
use crate::jni_cache::{
    call_method_cached, call_static_method_cached, get_field_cached, get_static_field_cached,
    new_object_cached, CachedFieldId, CachedMethodId, CachedStaticFieldId, CachedStaticMethodId,
};
use crate::runtime::{EnvType, JvmContext, McObject};

#[repr(transparent)]
#[derive(Debug)]
pub struct KeyMapping<'local>(pub JObject<'local>);

pub struct MinecraftClient;

impl MinecraftClient {
    pub fn get_instance<'local>(
        ctx: &mut JvmContext<'local>,
    ) -> Result<Option<JObject<'local>>, FabricError> {
        if ctx.env_type() != EnvType::Client {
            return Ok(None);
        }
        let cls = ctx.find_class("net/minecraft/client/Minecraft")?;
        let inst = ctx
            .env
            .call_static_method(cls, "getInstance", "()Lnet/minecraft/client/Minecraft;", &[])?
            .l()?;
        Ok(Some(inst))
    }

    pub fn get_model_manager<'local>(
        ctx: &mut JvmContext<'local>,
    ) -> Result<Option<JObject<'local>>, FabricError> {
        let Some(mc) = Self::get_instance(ctx)? else {
            return Ok(None);
        };
        static MID: OnceLock<CachedMethodId> = OnceLock::new();
        let mm = call_method_cached(
            &MID,
            &mut ctx.env,
            &mc,
            "net/minecraft/client/Minecraft",
            "getModelManager",
            "()Lnet/minecraft/client/resources/model/ModelManager;",
            &[],
        )?
        .l()?;
        Ok(Some(mm))
    }

    pub fn get_atlas_manager<'local>(
        ctx: &mut JvmContext<'local>,
    ) -> Result<Option<JObject<'local>>, FabricError> {
        let Some(mc) = Self::get_instance(ctx)? else {
            return Ok(None);
        };
        static MID: OnceLock<CachedMethodId> = OnceLock::new();
        let am = call_method_cached(
            &MID,
            &mut ctx.env,
            &mc,
            "net/minecraft/client/Minecraft",
            "getAtlasManager",
            "()Lnet/minecraft/client/resources/model/sprite/AtlasManager;",
            &[],
        )?
        .l()?;
        Ok(Some(am))
    }

    pub fn get_partial_ticks(ctx: &mut JvmContext<'_>) -> Result<f32, FabricError> {
        let Some(mc) = Self::get_instance(ctx)? else {
            return Ok(0.0);
        };
        static DT_MID: OnceLock<CachedMethodId> = OnceLock::new();
        let dt = call_method_cached(
            &DT_MID,
            &mut ctx.env,
            &mc,
            "net/minecraft/client/Minecraft",
            "getDeltaTracker",
            "()Lnet/minecraft/client/DeltaTracker;",
            &[],
        )?
        .l()?;
        static PT_MID: OnceLock<CachedMethodId> = OnceLock::new();
        Ok(call_method_cached(
            &PT_MID,
            &mut ctx.env,
            &dt,
            "net/minecraft/client/DeltaTracker",
            "getGameTimeDeltaPartialTick",
            "(Z)F",
            &[JValue::Bool(0)],
        )?
        .f()?)
    }

    pub fn get_block_state_parts<'local>(
        ctx: &mut JvmContext<'local>,
        state: &BlockState<'local>,
    ) -> Result<JObject<'local>, FabricError> {
        let mm = Self::get_model_manager(ctx)?
            .ok_or_else(|| FabricError::UnsupportedVersion("Not on client".into()))?;
        static GET_SET: OnceLock<CachedMethodId> = OnceLock::new();
        let set = call_method_cached(
            &GET_SET,
            &mut ctx.env,
            &mm,
            "net/minecraft/client/resources/model/ModelManager",
            "getBlockStateModelSet",
            "()Lnet/minecraft/client/renderer/block/BlockStateModelSet;",
            &[],
        )?
        .l()?;
        static GET_BSM: OnceLock<CachedMethodId> = OnceLock::new();
        let model = call_method_cached(
            &GET_BSM,
            &mut ctx.env,
            &set,
            "net/minecraft/client/renderer/block/BlockStateModelSet",
            "get",
            "(Lnet/minecraft/world/level/block/state/BlockState;)Lnet/minecraft/client/renderer/block/dispatch/BlockStateModel;",
            &[JValue::Object(state.as_jobject())],
        )?
        .l()?;
        Self::collect_parts_from_model(ctx, &model)
    }

    pub fn get_extra_model_parts<'local>(
        ctx: &mut JvmContext<'local>,
        extra_key: &JObject<'local>,
    ) -> Result<JObject<'local>, FabricError> {
        let mm = Self::get_model_manager(ctx)?
            .ok_or_else(|| FabricError::UnsupportedVersion("Not on client".into()))?;
        static GET_MODEL: OnceLock<CachedMethodId> = OnceLock::new();
        let model = call_method_cached(
            &GET_MODEL,
            &mut ctx.env,
            &mm,
            "net/fabricmc/fabric/api/client/model/loading/v1/FabricModelManager",
            "getModel",
            "(Lnet/fabricmc/fabric/api/client/model/loading/v1/ExtraModelKey;)Ljava/lang/Object;",
            &[JValue::Object(extra_key)],
        )?
        .l()?;
        Self::collect_parts_from_model(ctx, &model)
    }

    pub fn collect_parts_from_model<'local>(
        ctx: &mut JvmContext<'local>,
        block_state_model: &JObject<'local>,
    ) -> Result<JObject<'local>, FabricError> {
        static RNG_CREATE: OnceLock<CachedStaticMethodId> = OnceLock::new();
        let rng = call_static_method_cached(
            &RNG_CREATE,
            &mut ctx.env,
            "net/minecraft/util/RandomSource",
            "create",
            "(J)Lnet/minecraft/util/RandomSource;",
            &[JValue::Long(42)],
        )?
        .l()?;
        static LIST_CTOR: OnceLock<CachedMethodId> = OnceLock::new();
        let list = new_object_cached(&LIST_CTOR, &mut ctx.env, "java/util/ArrayList", "()V", &[])?;
        static COLLECT: OnceLock<CachedMethodId> = OnceLock::new();
        call_method_cached(
            &COLLECT,
            &mut ctx.env,
            block_state_model,
            "net/minecraft/client/renderer/block/dispatch/BlockStateModel",
            "collectParts",
            "(Lnet/minecraft/util/RandomSource;Ljava/util/List;)V",
            &[JValue::Object(&rng), JValue::Object(&list)],
        )?;
        Ok(list)
    }
}

pub struct BlockEntityRendererRegistry;

impl BlockEntityRendererRegistry {
    pub fn register<'local>(
        ctx: &mut JvmContext<'local>,
        be_type: &BlockEntityType<'local>,
        provider_obj: &JObject<'local>,
    ) -> Result<(), FabricError> {
        if ctx.env_type() != EnvType::Client {
            return Ok(());
        }
        static REG_MID: OnceLock<CachedStaticMethodId> = OnceLock::new();
        call_static_method_cached(
            &REG_MID,
            &mut ctx.env,
            "net/fabricmc/fabric/api/client/rendering/v1/BlockEntityRendererRegistry",
            "register",
            "(Lnet/minecraft/world/level/block/entity/BlockEntityType;Lnet/minecraft/client/renderer/blockentity/BlockEntityRendererProvider;)V",
            &[
                JValue::Object(be_type.as_jobject()),
                JValue::Object(provider_obj),
            ],
        )?;
        Ok(())
    }
}

pub struct ModelLoadingPluginHelper;

impl ModelLoadingPluginHelper {
    pub fn register<'local>(
        ctx: &mut JvmContext<'local>,
        plugin_obj: &JObject<'local>,
    ) -> Result<(), FabricError> {
        if ctx.env_type() != EnvType::Client {
            return Ok(());
        }
        static REG: OnceLock<CachedStaticMethodId> = OnceLock::new();
        call_static_method_cached(
            &REG,
            &mut ctx.env,
            "net/fabricmc/fabric/api/client/model/loading/v1/ModelLoadingPlugin",
            "register",
            "(Lnet/fabricmc/fabric/api/client/model/loading/v1/ModelLoadingPlugin;)V",
            &[JValue::Object(plugin_obj)],
        )?;
        Ok(())
    }

    pub fn create_extra_key<'local>(
        ctx: &mut JvmContext<'local>,
    ) -> Result<JObject<'local>, FabricError> {
        static CREATE: OnceLock<CachedStaticMethodId> = OnceLock::new();
        Ok(call_static_method_cached(
            &CREATE,
            &mut ctx.env,
            "net/fabricmc/fabric/api/client/model/loading/v1/ExtraModelKey",
            "create",
            "()Lnet/fabricmc/fabric/api/client/model/loading/v1/ExtraModelKey;",
            &[],
        )?
        .l()?)
    }

    pub fn add_block_state_model<'local>(
        ctx: &mut JvmContext<'local>,
        plugin_ctx: &JObject<'local>,
        key: &JObject<'local>,
        model_id: &Identifier,
    ) -> Result<(), FabricError> {
        let ident_cls = crate::api::base::identifier_java_class(ctx);
        let id_obj = model_id.to_java(ctx)?;
        static BSM: OnceLock<CachedStaticMethodId> = OnceLock::new();
        let unbaked = call_static_method_cached(
            &BSM,
            &mut ctx.env,
            "net/fabricmc/fabric/api/client/model/loading/v1/SimpleUnbakedExtraModel",
            "blockStateModel",
            &format!("(L{ident_cls};)Lnet/fabricmc/fabric/api/client/model/loading/v1/SimpleUnbakedExtraModel;"),
            &[JValue::Object(&id_obj)],
        )?
        .l()?;
        static ADD_MODEL: OnceLock<CachedMethodId> = OnceLock::new();
        call_method_cached(
            &ADD_MODEL,
            &mut ctx.env,
            plugin_ctx,
            "net/fabricmc/fabric/api/client/model/loading/v1/ModelLoadingPlugin$Context",
            "addModel",
            "(Lnet/fabricmc/fabric/api/client/model/loading/v1/ExtraModelKey;Lnet/fabricmc/fabric/api/client/model/loading/v1/UnbakedExtraModel;)V",
            &[JValue::Object(key), JValue::Object(&unbaked)],
        )?;
        Ok(())
    }
}

/// Wrapper for `com.mojang.blaze3d.vertex.PoseStack`.
#[repr(transparent)]
#[derive(Debug)]
pub struct PoseStack<'local>(pub JObject<'local>);

impl<'local> PoseStack<'local> {
    pub fn push_pose(&self, ctx: &mut JvmContext<'local>) -> Result<(), FabricError> {
        static MID: OnceLock<CachedMethodId> = OnceLock::new();
        call_method_cached(
            &MID,
            &mut ctx.env,
            &self.0,
            "com/mojang/blaze3d/vertex/PoseStack",
            "pushPose",
            "()V",
            &[],
        )?;
        Ok(())
    }

    pub fn pop_pose(&self, ctx: &mut JvmContext<'local>) -> Result<(), FabricError> {
        static MID: OnceLock<CachedMethodId> = OnceLock::new();
        call_method_cached(
            &MID,
            &mut ctx.env,
            &self.0,
            "com/mojang/blaze3d/vertex/PoseStack",
            "popPose",
            "()V",
            &[],
        )?;
        Ok(())
    }

    pub fn translate(&self, ctx: &mut JvmContext<'local>, x: f64, y: f64, z: f64) -> Result<(), FabricError> {
        static MID: OnceLock<CachedMethodId> = OnceLock::new();
        call_method_cached(
            &MID,
            &mut ctx.env,
            &self.0,
            "com/mojang/blaze3d/vertex/PoseStack",
            "translate",
            "(DDD)V",
            &[JValue::Double(x), JValue::Double(y), JValue::Double(z)],
        )?;
        Ok(())
    }

    pub fn scale(&self, ctx: &mut JvmContext<'local>, x: f32, y: f32, z: f32) -> Result<(), FabricError> {
        static MID: OnceLock<CachedMethodId> = OnceLock::new();
        call_method_cached(
            &MID,
            &mut ctx.env,
            &self.0,
            "com/mojang/blaze3d/vertex/PoseStack",
            "scale",
            "(FFF)V",
            &[JValue::Float(x), JValue::Float(y), JValue::Float(z)],
        )?;
        Ok(())
    }

    pub fn rotate_degrees(
        &self,
        ctx: &mut JvmContext<'local>,
        axis: Axis,
        degrees: f32,
    ) -> Result<(), FabricError> {
        let field = match axis {
            Axis::X => "XP",
            Axis::Y => "YP",
            Axis::Z => "ZP",
        };
        let axis_cls = ctx.find_class("com/mojang/math/Axis")?;
        let axis_obj = ctx
            .env
            .get_static_field(&axis_cls, field, "Lcom/mojang/math/Axis;")?
            .l()?;
        static ROT_MID: OnceLock<CachedMethodId> = OnceLock::new();
        call_method_cached(
            &ROT_MID,
            &mut ctx.env,
            &self.0,
            "com/mojang/blaze3d/vertex/PoseStack",
            "rotateDegrees",
            "(Lcom/mojang/math/Axis;F)V",
            &[JValue::Object(&axis_obj), JValue::Float(degrees)],
        )?;
        Ok(())
    }
}

/// Client rendering helpers.
///
/// Methods using `RenderTypes`, `OrderedSubmitNodeCollector`, `BlockEntityRenderState`,
/// `ItemStackRenderState`, or `QuadCollection$Builder` target MC `26.3+` and explicitly return
/// [`FabricError::UnsupportedVersion`] on legacy releases (`1.20.x–1.21.11`).
/// [`RenderHelpers::no_overlay`], [`RenderHelpers::fill_rect`], and
/// [`RenderHelpers::draw_text`] work across both legacy (`1.20.1+`) and modern (`26.3+`) APIs.
pub struct RenderHelpers;

impl RenderHelpers {
    fn require_class(
        ctx: &mut JvmContext<'_>,
        cls: &str,
        feature: &str,
    ) -> Result<(), FabricError> {
        if ctx.has_class(cls) {
            Ok(())
        } else {
            Err(FabricError::UnsupportedVersion(format!(
                "{feature} requires MC 26.3+ ({cls} not present on this runtime)"
            )))
        }
    }

    /// Returns `RenderTypes.cutoutMovingBlock()` (`MC 26.3+` only; returns `UnsupportedVersion` on `<= 1.21.11`).
    pub fn cutout_moving_block<'local>(
        ctx: &mut JvmContext<'local>,
    ) -> Result<JObject<'local>, FabricError> {
        Self::require_class(
            ctx,
            "net/minecraft/client/renderer/rendertype/RenderTypes",
            "RenderHelpers::cutout_moving_block",
        )?;
        static MID: OnceLock<CachedStaticMethodId> = OnceLock::new();
        Ok(call_static_method_cached(
            &MID,
            &mut ctx.env,
            "net/minecraft/client/renderer/rendertype/RenderTypes",
            "cutoutMovingBlock",
            "()Lnet/minecraft/client/renderer/rendertype/RenderType;",
            &[],
        )?
        .l()?)
    }

    pub fn no_overlay(ctx: &mut JvmContext<'_>) -> Result<i32, FabricError> {
        static FID: OnceLock<CachedStaticFieldId> = OnceLock::new();
        Ok(get_static_field_cached(
            &FID,
            &mut ctx.env,
            "net/minecraft/client/renderer/texture/OverlayTexture",
            "NO_OVERLAY",
            "I",
        )?
        .i()?)
    }

    /// Fills a 2D rectangle on either `GuiGraphics` (`1.20.x–1.21.x`) or `GuiGraphicsExtractor` (`26.3+`).
    pub fn fill_rect<'local>(
        ctx: &mut JvmContext<'local>,
        graphics: &JObject<'local>,
        x1: i32,
        y1: i32,
        x2: i32,
        y2: i32,
        argb: i32,
    ) -> Result<(), FabricError> {
        let args = [
            JValue::Int(x1),
            JValue::Int(y1),
            JValue::Int(x2),
            JValue::Int(y2),
            JValue::Int(argb),
        ];
        ctx.call_with_version_fallback(
            "RenderHelpers::fill_rect",
            |c| {
                static MID_NEW: OnceLock<CachedMethodId> = OnceLock::new();
                call_method_cached(
                    &MID_NEW,
                    &mut c.env,
                    graphics,
                    "net/minecraft/client/gui/GuiGraphicsExtractor",
                    "fill",
                    "(IIIII)V",
                    &args,
                )?;
                Ok(())
            },
            |c| {
                static MID_OLD: OnceLock<CachedMethodId> = OnceLock::new();
                call_method_cached(
                    &MID_OLD,
                    &mut c.env,
                    graphics,
                    "net/minecraft/client/gui/GuiGraphics",
                    "fill",
                    "(IIIII)V",
                    &args,
                )?;
                Ok(())
            },
        )
    }

    /// Draws a string via `GuiGraphicsExtractor.text` (`26.3+`) or `GuiGraphics.drawString` (`1.20.x–1.21.x`).
    pub fn draw_text<'local>(
        ctx: &mut JvmContext<'local>,
        graphics: &JObject<'local>,
        font: &JObject<'local>,
        text: &str,
        x: i32,
        y: i32,
        argb: i32,
    ) -> Result<(), FabricError> {
        let jstr = ctx.new_string(text)?;
        let jstr_obj: JObject = jstr.into();
        ctx.call_with_version_fallback(
            "RenderHelpers::draw_text",
            |c| {
                static MID_NEW: OnceLock<CachedMethodId> = OnceLock::new();
                call_method_cached(
                    &MID_NEW,
                    &mut c.env,
                    graphics,
                    "net/minecraft/client/gui/GuiGraphicsExtractor",
                    "text",
                    "(Lnet/minecraft/client/gui/Font;Ljava/lang/String;III)V",
                    &[
                        JValue::Object(font),
                        JValue::Object(&jstr_obj),
                        JValue::Int(x),
                        JValue::Int(y),
                        JValue::Int(argb),
                    ],
                )?;
                Ok(())
            },
            |c| {
                static MID_OLD: OnceLock<CachedMethodId> = OnceLock::new();
                call_method_cached(
                    &MID_OLD,
                    &mut c.env,
                    graphics,
                    "net/minecraft/client/gui/GuiGraphics",
                    "drawString",
                    "(Lnet/minecraft/client/gui/Font;Ljava/lang/String;III)I",
                    &[
                        JValue::Object(font),
                        JValue::Object(&jstr_obj),
                        JValue::Int(x),
                        JValue::Int(y),
                        JValue::Int(argb),
                    ],
                )?;
                Ok(())
            },
        )
    }

    /// Submits a block model (`MC 26.3+` only; returns `UnsupportedVersion` on `<= 1.21.11`).
    pub fn submit_block_model<'local>(
        ctx: &mut JvmContext<'local>,
        collector: &JObject<'local>,
        pose_stack: &PoseStack<'local>,
        render_type: &JObject<'local>,
        parts_list: &JObject<'local>,
        light_coords: i32,
        overlay_coords: i32,
    ) -> Result<(), FabricError> {
        Self::require_class(
            ctx,
            "net/minecraft/client/renderer/OrderedSubmitNodeCollector",
            "RenderHelpers::submit_block_model",
        )?;
        let tint_arr = ctx.env.new_int_array(0)?;
        let tint_obj: JObject = tint_arr.into();
        static SUB_MID: OnceLock<CachedMethodId> = OnceLock::new();
        call_method_cached(
            &SUB_MID,
            &mut ctx.env,
            collector,
            "net/minecraft/client/renderer/OrderedSubmitNodeCollector",
            "submitBlockModel",
            "(Lcom/mojang/blaze3d/vertex/PoseStack;Lnet/minecraft/client/renderer/rendertype/RenderType;Ljava/util/List;[IIII)V",
            &[
                JValue::Object(&pose_stack.0),
                JValue::Object(render_type),
                JValue::Object(parts_list),
                JValue::Object(&tint_obj),
                JValue::Int(light_coords),
                JValue::Int(overlay_coords),
                JValue::Int(0),
            ],
        )?;
        Ok(())
    }

    /// Calls `BlockEntityRenderState.extractBase` (`MC 26.3+` only).
    pub fn extract_base_render_state<'local>(
        ctx: &mut JvmContext<'local>,
        be: &JObject<'local>,
        render_state: &JObject<'local>,
        crumbling: &JObject<'local>,
    ) -> Result<(), FabricError> {
        Self::require_class(
            ctx,
            "net/minecraft/client/renderer/blockentity/state/BlockEntityRenderState",
            "RenderHelpers::extract_base_render_state",
        )?;
        static EX_MID: OnceLock<CachedStaticMethodId> = OnceLock::new();
        call_static_method_cached(
            &EX_MID,
            &mut ctx.env,
            "net/minecraft/client/renderer/blockentity/state/BlockEntityRenderState",
            "extractBase",
            "(Lnet/minecraft/world/level/block/entity/BlockEntity;Lnet/minecraft/client/renderer/blockentity/state/BlockEntityRenderState;Lnet/minecraft/client/renderer/feature/ModelFeatureRenderer$CrumblingOverlay;)V",
            &[
                JValue::Object(be),
                JValue::Object(render_state),
                JValue::Object(crumbling),
            ],
        )?;
        Ok(())
    }

    pub fn render_state_light_coords<'a>(
        ctx: &mut JvmContext<'a>,
        render_state: &JObject<'a>,
    ) -> Result<i32, FabricError> {
        static F_LIGHT: OnceLock<CachedFieldId> = OnceLock::new();
        Ok(get_field_cached(
            &F_LIGHT,
            &mut ctx.env,
            render_state,
            "net/minecraft/client/renderer/blockentity/state/BlockEntityRenderState",
            "lightCoords",
            "I",
        )?
        .i()?)
    }

    pub fn new_item_stack_render_state<'local>(
        ctx: &mut JvmContext<'local>,
    ) -> Result<JObject<'local>, FabricError> {
        Self::require_class(
            ctx,
            "net/minecraft/client/renderer/item/ItemStackRenderState",
            "RenderHelpers::new_item_stack_render_state",
        )?;
        static CTOR: OnceLock<CachedMethodId> = OnceLock::new();
        new_object_cached(
            &CTOR,
            &mut ctx.env,
            "net/minecraft/client/renderer/item/ItemStackRenderState",
            "()V",
            &[],
        )
    }

    pub fn update_item_render_state<'local>(
        ctx: &mut JvmContext<'local>,
        item_model_resolver: &JObject<'local>,
        render_state: &JObject<'local>,
        stack: &ItemStack<'local>,
        display_ctx_field: &str,
        level: &Level<'local>,
        seed: i32,
    ) -> Result<(), FabricError> {
        let dc_cls = ctx.find_class("net/minecraft/world/item/ItemDisplayContext")?;
        let dc_obj = ctx
            .env
            .get_static_field(
                &dc_cls,
                display_ctx_field,
                "Lnet/minecraft/world/item/ItemDisplayContext;",
            )?
            .l()?;
        static UPD: OnceLock<CachedMethodId> = OnceLock::new();
        call_method_cached(
            &UPD,
            &mut ctx.env,
            item_model_resolver,
            "net/minecraft/client/renderer/item/ItemModelResolver",
            "updateForTopItem",
            "(Lnet/minecraft/client/renderer/item/ItemStackRenderState;Lnet/minecraft/world/item/ItemStack;Lnet/minecraft/world/item/ItemDisplayContext;Lnet/minecraft/world/level/Level;Lnet/minecraft/world/entity/ItemOwner;I)V",
            &[
                JValue::Object(render_state),
                JValue::Object(stack.as_jobject()),
                JValue::Object(&dc_obj),
                JValue::Object(level.as_jobject()),
                JValue::Object(&JObject::null()),
                JValue::Int(seed),
            ],
        )?;
        Ok(())
    }

    pub fn submit_item_render_state<'local>(
        ctx: &mut JvmContext<'local>,
        render_state: &JObject<'local>,
        pose_stack: &PoseStack<'local>,
        collector: &JObject<'local>,
        light_coords: i32,
        overlay_coords: i32,
    ) -> Result<(), FabricError> {
        static SUB: OnceLock<CachedMethodId> = OnceLock::new();
        call_method_cached(
            &SUB,
            &mut ctx.env,
            render_state,
            "net/minecraft/client/renderer/item/ItemStackRenderState",
            "submit",
            "(Lcom/mojang/blaze3d/vertex/PoseStack;Lnet/minecraft/client/renderer/SubmitNodeCollector;III)V",
            &[
                JValue::Object(&pose_stack.0),
                JValue::Object(collector),
                JValue::Int(light_coords),
                JValue::Int(overlay_coords),
                JValue::Int(0),
            ],
        )?;
        Ok(())
    }

    pub fn get_block_sprite<'local>(
        ctx: &mut JvmContext<'local>,
        texture_id: &Identifier,
    ) -> Result<SpriteInfo<'local>, FabricError> {
        Self::require_class(
            ctx,
            "net/minecraft/client/resources/model/sprite/SpriteId",
            "RenderHelpers::get_block_sprite",
        )?;
        let am = MinecraftClient::get_atlas_manager(ctx)?
            .ok_or_else(|| FabricError::UnsupportedVersion("Not on client".into()))?;
        let atlas_cls = ctx.find_class("net/minecraft/client/renderer/texture/TextureAtlas")?;
        let ident_cls = crate::api::base::identifier_java_class(ctx);
        let blocks_atlas = ctx
            .env
            .get_static_field(&atlas_cls, "LOCATION_BLOCKS", format!("L{ident_cls};"))?
            .l()?;
        let tex_obj = texture_id.to_java(ctx)?;
        static SID_CTOR: OnceLock<CachedMethodId> = OnceLock::new();
        let sprite_id = new_object_cached(
            &SID_CTOR,
            &mut ctx.env,
            "net/minecraft/client/resources/model/sprite/SpriteId",
            &format!("(L{ident_cls};L{ident_cls};)V"),
            &[JValue::Object(&blocks_atlas), JValue::Object(&tex_obj)],
        )?;
        static GET_SPRITE: OnceLock<CachedMethodId> = OnceLock::new();
        let sprite = call_method_cached(
            &GET_SPRITE,
            &mut ctx.env,
            &am,
            "net/minecraft/client/resources/model/sprite/AtlasManager",
            "get",
            "(Lnet/minecraft/client/resources/model/sprite/SpriteId;)Lnet/minecraft/client/renderer/texture/TextureAtlasSprite;",
            &[JValue::Object(&sprite_id)],
        )?
        .l()?;

        static U0: OnceLock<CachedMethodId> = OnceLock::new();
        static U1: OnceLock<CachedMethodId> = OnceLock::new();
        static V0: OnceLock<CachedMethodId> = OnceLock::new();
        static V1: OnceLock<CachedMethodId> = OnceLock::new();
        let u0 = call_method_cached(&U0, &mut ctx.env, &sprite, "net/minecraft/client/renderer/texture/TextureAtlasSprite", "getU0", "()F", &[])?.f()?;
        let u1 = call_method_cached(&U1, &mut ctx.env, &sprite, "net/minecraft/client/renderer/texture/TextureAtlasSprite", "getU1", "()F", &[])?.f()?;
        let v0 = call_method_cached(&V0, &mut ctx.env, &sprite, "net/minecraft/client/renderer/texture/TextureAtlasSprite", "getV0", "()F", &[])?.f()?;
        let v1 = call_method_cached(&V1, &mut ctx.env, &sprite, "net/minecraft/client/renderer/texture/TextureAtlasSprite", "getV1", "()F", &[])?.f()?;

        Ok(SpriteInfo {
            sprite,
            u0,
            u1,
            v0,
            v1,
        })
    }

    pub fn build_simple_model_parts_list<'local>(
        ctx: &mut JvmContext<'local>,
        quads: &[BakedQuadSpec<'_, 'local>],
        particle_sprite: &JObject<'local>,
    ) -> Result<JObject<'local>, FabricError> {
        Self::require_class(
            ctx,
            "net/minecraft/client/resources/model/geometry/QuadCollection$Builder",
            "RenderHelpers::build_simple_model_parts_list",
        )?;
        static BUILDER_CTOR: OnceLock<CachedMethodId> = OnceLock::new();
        let builder = new_object_cached(
            &BUILDER_CTOR,
            &mut ctx.env,
            "net/minecraft/client/resources/model/geometry/QuadCollection$Builder",
            "()V",
            &[],
        )?;

        let transp_cls = ctx.find_class("com/mojang/blaze3d/platform/Transparency")?;
        let transp_transparent = ctx
            .env
            .get_static_field(&transp_cls, "TRANSPARENT", "Lcom/mojang/blaze3d/platform/Transparency;")?
            .l()?;

        static MAT_BAKED_CTOR: OnceLock<CachedMethodId> = OnceLock::new();
        static MAT_INFO_OF: OnceLock<CachedStaticMethodId> = OnceLock::new();
        static VEC3_CTOR: OnceLock<CachedMethodId> = OnceLock::new();
        static UV_PACK: OnceLock<CachedStaticMethodId> = OnceLock::new();
        static QUAD_CTOR: OnceLock<CachedMethodId> = OnceLock::new();
        static ADD_UNCULLED: OnceLock<CachedMethodId> = OnceLock::new();

        for q in quads {
            let q_dir = q.dir;
            let q_light = q.light_emission;
            let q_pos = q.pos;
            let q_uv = q.uv;
            let q_sprite = q.sprite;
            ctx.with_local_frame(24, |fc| {
                let mat_baked = new_object_cached(
                    &MAT_BAKED_CTOR,
                    &mut fc.env,
                    "net/minecraft/client/resources/model/sprite/Material$Baked",
                    "(Lnet/minecraft/client/renderer/texture/TextureAtlasSprite;Z)V",
                    &[JValue::Object(q_sprite), JValue::Bool(0)],
                )?;
                let dir_obj = q_dir.to_java(fc)?;
                let mat_info = call_static_method_cached(
                    &MAT_INFO_OF,
                    &mut fc.env,
                    "net/minecraft/client/resources/model/geometry/BakedQuad$MaterialInfo",
                    "of",
                    "(Lnet/minecraft/client/resources/model/sprite/Material$Baked;Lcom/mojang/blaze3d/platform/Transparency;ILnet/minecraft/core/Direction;I)Lnet/minecraft/client/resources/model/geometry/BakedQuad$MaterialInfo;",
                    &[
                        JValue::Object(&mat_baked),
                        JValue::Object(&transp_transparent),
                        JValue::Int(-1),
                        JValue::Object(&dir_obj),
                        JValue::Int(q_light),
                    ],
                )?
                .l()?;

                let p0 = new_object_cached(&VEC3_CTOR, &mut fc.env, "org/joml/Vector3f", "(FFF)V", &[JValue::Float(q_pos[0][0]), JValue::Float(q_pos[0][1]), JValue::Float(q_pos[0][2])])?;
                let p1 = new_object_cached(&VEC3_CTOR, &mut fc.env, "org/joml/Vector3f", "(FFF)V", &[JValue::Float(q_pos[1][0]), JValue::Float(q_pos[1][1]), JValue::Float(q_pos[1][2])])?;
                let p2 = new_object_cached(&VEC3_CTOR, &mut fc.env, "org/joml/Vector3f", "(FFF)V", &[JValue::Float(q_pos[2][0]), JValue::Float(q_pos[2][1]), JValue::Float(q_pos[2][2])])?;
                let p3 = new_object_cached(&VEC3_CTOR, &mut fc.env, "org/joml/Vector3f", "(FFF)V", &[JValue::Float(q_pos[3][0]), JValue::Float(q_pos[3][1]), JValue::Float(q_pos[3][2])])?;

                let uv0 = call_static_method_cached(&UV_PACK, &mut fc.env, "net/minecraft/client/model/geom/builders/UVPair", "pack", "(FF)J", &[JValue::Float(q_uv[0][0]), JValue::Float(q_uv[0][1])])?.j()?;
                let uv1 = call_static_method_cached(&UV_PACK, &mut fc.env, "net/minecraft/client/model/geom/builders/UVPair", "pack", "(FF)J", &[JValue::Float(q_uv[1][0]), JValue::Float(q_uv[1][1])])?.j()?;
                let uv2 = call_static_method_cached(&UV_PACK, &mut fc.env, "net/minecraft/client/model/geom/builders/UVPair", "pack", "(FF)J", &[JValue::Float(q_uv[2][0]), JValue::Float(q_uv[2][1])])?.j()?;
                let uv3 = call_static_method_cached(&UV_PACK, &mut fc.env, "net/minecraft/client/model/geom/builders/UVPair", "pack", "(FF)J", &[JValue::Float(q_uv[3][0]), JValue::Float(q_uv[3][1])])?.j()?;

                let bquad = new_object_cached(
                    &QUAD_CTOR,
                    &mut fc.env,
                    "net/minecraft/client/resources/model/geometry/BakedQuad",
                    "(Lorg/joml/Vector3fc;Lorg/joml/Vector3fc;Lorg/joml/Vector3fc;Lorg/joml/Vector3fc;JJJJLnet/minecraft/core/Direction;Lnet/minecraft/client/resources/model/geometry/BakedQuad$MaterialInfo;)V",
                    &[
                        JValue::Object(&p0),
                        JValue::Object(&p1),
                        JValue::Object(&p2),
                        JValue::Object(&p3),
                        JValue::Long(uv0),
                        JValue::Long(uv1),
                        JValue::Long(uv2),
                        JValue::Long(uv3),
                        JValue::Object(&dir_obj),
                        JValue::Object(&mat_info),
                    ],
                )?;

                let builder_ref = fc.borrow_raw_obj(&builder);
                call_method_cached(
                    &ADD_UNCULLED,
                    &mut fc.env,
                    &builder_ref,
                    "net/minecraft/client/resources/model/geometry/QuadCollection$Builder",
                    "addUnculledFace",
                    "(Lnet/minecraft/client/resources/model/geometry/BakedQuad;)Lnet/minecraft/client/resources/model/geometry/QuadCollection$Builder;",
                    &[JValue::Object(&bquad)],
                )?;
                Ok(())
            })?;
        }

        static BUILD_QC: OnceLock<CachedMethodId> = OnceLock::new();
        let quad_col = call_method_cached(
            &BUILD_QC,
            &mut ctx.env,
            &builder,
            "net/minecraft/client/resources/model/geometry/QuadCollection$Builder",
            "build",
            "()Lnet/minecraft/client/resources/model/geometry/QuadCollection;",
            &[],
        )?
        .l()?;

        let part_mat = new_object_cached(
            &MAT_BAKED_CTOR,
            &mut ctx.env,
            "net/minecraft/client/resources/model/sprite/Material$Baked",
            "(Lnet/minecraft/client/renderer/texture/TextureAtlasSprite;Z)V",
            &[JValue::Object(particle_sprite), JValue::Bool(0)],
        )?;
        static WRAPPER_CTOR: OnceLock<CachedMethodId> = OnceLock::new();
        let wrapper = new_object_cached(
            &WRAPPER_CTOR,
            &mut ctx.env,
            "net/minecraft/client/resources/model/SimpleModelWrapper",
            "(Lnet/minecraft/client/resources/model/geometry/QuadCollection;ZLnet/minecraft/client/resources/model/sprite/Material$Baked;)V",
            &[
                JValue::Object(&quad_col),
                JValue::Bool(1),
                JValue::Object(&part_mat),
            ],
        )?;

        static SINGLETON: OnceLock<CachedStaticMethodId> = OnceLock::new();
        Ok(call_static_method_cached(
            &SINGLETON,
            &mut ctx.env,
            "java/util/Collections",
            "singletonList",
            "(Ljava/lang/Object;)Ljava/util/List;",
            &[JValue::Object(&wrapper)],
        )?
        .l()?)
    }
}

pub struct SpriteInfo<'local> {
    pub sprite: JObject<'local>,
    pub u0: f32,
    pub u1: f32,
    pub v0: f32,
    pub v1: f32,
}

pub struct BakedQuadSpec<'a, 'local> {
    pub pos: [[f32; 3]; 4],
    pub uv: [[f32; 2]; 4],
    pub dir: Direction,
    pub sprite: &'a JObject<'local>,
    pub light_emission: i32,
}

/// Registers custom `EntityRendererProvider` factories on `EnvType::Client`.
pub struct EntityRendererRegistry;

impl EntityRendererRegistry {
    /// Registers an [`EntityRendererProvider`] proxy for `entity_type`.
    pub fn register<F>(
        ctx: &mut JvmContext<'_>,
        entity_type: &EntityType<'_>,
        mut factory: F,
    ) -> Result<(), FabricError>
    where
        F: for<'a> FnMut(&mut JvmContext<'a>, &JObject<'a>) -> Result<JObject<'a>, FabricError>
            + Send
            + 'static,
    {
        if ctx.env_type() != EnvType::Client {
            return Ok(());
        }
        let closure = obj_closure(move |env: &mut JNIEnv, args: &[JObject]| {
            let mut inner = JvmContext::from_env(unsafe { JNIEnv::from_raw(env.get_raw()) }?);
            factory(&mut inner, &args[0])
        });
        let provider = create_dynamic_proxy(
            &mut ctx.env,
            "net/minecraft/client/renderer/entity/EntityRendererProvider",
            closure,
        )?;
        static REG_ID: OnceLock<CachedStaticMethodId> = OnceLock::new();
        call_static_method_cached(
            &REG_ID,
            &mut ctx.env,
            "net/fabricmc/fabric/api/client/rendering/v1/EntityRendererRegistry",
            "register",
            "(Lnet/minecraft/world/entity/EntityType;Lnet/minecraft/client/renderer/entity/EntityRendererProvider;)V",
            &[JValue::Object(&entity_type.0), JValue::Object(&provider)],
        )?;
        Ok(())
    }
}

pub struct BlockColorRegistry;

impl BlockColorRegistry {
    /// Registers a dynamic block tint color provider across MC `1.20.x–1.21.11`
    /// (`ColorProviderRegistry.BLOCK`) and `26.3+` (`BlockColorRegistry`).
    pub fn register<F>(
        ctx: &mut JvmContext<'_>,
        blocks: &[&Block<'_>],
        color_fn: F,
    ) -> Result<(), FabricError>
    where
        F: for<'a> FnMut(
                &mut JvmContext<'a>,
                &BlockState<'a>,
                &JObject<'a>,
                &BlockPos<'a>,
                i32,
            ) -> Result<i32, FabricError>
            + Send
            + 'static,
    {
        if ctx.env_type() != EnvType::Client || blocks.is_empty() {
            return Ok(());
        }
        let block_cls = ctx.find_class("net/minecraft/world/level/block/Block")?;
        let block_arr = ctx.env.new_object_array(
            blocks.len() as i32,
            block_cls,
            JObject::null(),
        )?;
        for (i, b) in blocks.iter().enumerate() {
            ctx.env.set_object_array_element(&block_arr, i as i32, &b.0)?;
        }
        let arr_obj: JObject = block_arr.into();
        let cb = std::sync::Arc::new(std::sync::Mutex::new(color_fn));
        let cb_old = std::sync::Arc::clone(&cb);
        let cb_new = cb;

        ctx.call_with_version_fallback(
            "BlockColorRegistry::register",
            |c| {
                let cpr_cls = "net/fabricmc/fabric/api/client/rendering/v1/ColorProviderRegistry";
                let jcls = c.find_class(cpr_cls)?;
                let holder = c
                    .env
                    .get_static_field(
                        jcls,
                        "BLOCK",
                        "Lnet/fabricmc/fabric/api/client/rendering/v1/ColorProviderRegistry;",
                    )?
                    .l()?;
                let closure = obj_closure(move |env: &mut JNIEnv, args: &[JObject]| {
                    let mut inner = JvmContext::from_env(unsafe { JNIEnv::from_raw(env.get_raw()) }?);
                    let state = inner.borrow::<BlockState>(&args[0]);
                    let pos = inner.borrow::<BlockPos>(&args[2]);
                    let tint_idx = crate::api::base::unbox_int(&mut inner, &args[3])?;
                    let rgb = {
                        let mut guard = cb_old.lock().map_err(|_| {
                            FabricError::Internal("BlockColorRegistry lock poisoned".into())
                        })?;
                        (*guard)(&mut inner, &state, &args[1], &pos, tint_idx)?
                    };
                    box_int(&mut inner, rgb)
                });
                let color_proxy = create_dynamic_proxy(
                    &mut c.env,
                    "net/minecraft/client/color/block/BlockColor",
                    closure,
                )?;
                static REG_OLD: OnceLock<CachedMethodId> = OnceLock::new();
                call_method_cached(
                    &REG_OLD,
                    &mut c.env,
                    &holder,
                    cpr_cls,
                    "register",
                    "(Ljava/lang/Object;[Ljava/lang/Object;)V",
                    &[JValue::Object(&color_proxy), JValue::Object(&arr_obj)],
                )?;
                Ok(())
            },
            |c| {
                let closure = void_closure(move |env: &mut JNIEnv, args: &[JObject]| {
                    let mut inner = JvmContext::from_env(unsafe { JNIEnv::from_raw(env.get_raw()) }?);
                    let state = inner.borrow::<BlockState>(&args[0]);
                    let pos = inner.borrow::<BlockPos>(&args[2]);
                    let rgb = {
                        let mut guard = cb_new.lock().map_err(|_| {
                            FabricError::Internal("BlockColorRegistry lock poisoned".into())
                        })?;
                        (*guard)(&mut inner, &state, &args[1], &pos, 0)?
                    };
                    static ADD_INT: OnceLock<CachedMethodId> = OnceLock::new();
                    call_method_cached(
                        &ADD_INT,
                        &mut inner.env,
                        &args[3],
                        "it/unimi/dsi/fastutil/ints/IntList",
                        "add",
                        "(I)Z",
                        &[JValue::Int(rgb)],
                    )?;
                    Ok(())
                });
                let factory_proxy = create_dynamic_proxy(
                    &mut c.env,
                    "net/fabricmc/fabric/api/client/rendering/v1/BlockTintsFactory",
                    closure,
                )?;
                static REG_NEW: OnceLock<CachedStaticMethodId> = OnceLock::new();
                call_static_method_cached(
                    &REG_NEW,
                    &mut c.env,
                    "net/fabricmc/fabric/api/client/rendering/v1/BlockColorRegistry",
                    "register",
                    "(Lnet/fabricmc/fabric/api/client/rendering/v1/BlockTintsFactory;[Lnet/minecraft/world/level/block/Block;)V",
                    &[JValue::Object(&factory_proxy), JValue::Object(&arr_obj)],
                )?;
                Ok(())
            },
        )
    }

    /// Registers a dynamic item tint provider (`ColorProviderRegistry.ITEM` on MC `1.20.x–1.21.3`).
    pub fn register_item<F>(
        ctx: &mut JvmContext<'_>,
        items: &[&Item<'_>],
        mut color_fn: F,
    ) -> Result<(), FabricError>
    where
        F: for<'a> FnMut(&mut JvmContext<'a>, &ItemStack<'a>, i32) -> Result<i32, FabricError>
            + Send
            + 'static,
    {
        if ctx.env_type() != EnvType::Client || items.is_empty() {
            return Ok(());
        }
        let cpr_cls = "net/fabricmc/fabric/api/client/rendering/v1/ColorProviderRegistry";
        if !ctx.has_class(cpr_cls) {
            return Err(FabricError::UnsupportedVersion(
                "BlockColorRegistry::register_item requires MC 1.20.x–1.21.3 (replaced by item tint data components in 1.21.4+ / 26.3+)".to_string(),
            ));
        }
        let jcls = ctx.find_class(cpr_cls)?;
        let holder = ctx
            .env
            .get_static_field(
                jcls,
                "ITEM",
                "Lnet/fabricmc/fabric/api/client/rendering/v1/ColorProviderRegistry;",
            )?
            .l()?;
        let item_cls = ctx.find_class("net/minecraft/world/level/ItemLike")?;
        let item_arr = ctx.env.new_object_array(items.len() as i32, item_cls, JObject::null())?;
        for (i, it) in items.iter().enumerate() {
            ctx.env.set_object_array_element(&item_arr, i as i32, &it.0)?;
        }
        let arr_obj: JObject = item_arr.into();
        let closure = obj_closure(move |env: &mut JNIEnv, args: &[JObject]| {
            let mut inner = JvmContext::from_env(unsafe { JNIEnv::from_raw(env.get_raw()) }?);
            let stack = inner.borrow::<ItemStack>(&args[0]);
            let tint = crate::api::base::unbox_int(&mut inner, &args[1])?;
            let rgb = color_fn(&mut inner, &stack, tint)?;
            box_int(&mut inner, rgb)
        });
        let item_color = create_dynamic_proxy(
            &mut ctx.env,
            "net/minecraft/client/color/item/ItemColor",
            closure,
        )?;
        static REG_ITEM: OnceLock<CachedMethodId> = OnceLock::new();
        call_method_cached(
            &REG_ITEM,
            &mut ctx.env,
            &holder,
            cpr_cls,
            "register",
            "(Ljava/lang/Object;[Ljava/lang/Object;)V",
            &[JValue::Object(&item_color), JValue::Object(&arr_obj)],
        )?;
        Ok(())
    }
}
pub struct ItemTooltipCallback;

impl ItemTooltipCallback {
    pub fn register<F>(ctx: &mut JvmContext<'_>, mut f: F) -> Result<(), FabricError>
    where
        F: for<'a> FnMut(&mut JvmContext<'a>, &JObject<'a>, &JObject<'a>, &JObject<'a>) -> Result<(), FabricError>
            + Send
            + 'static,
    {
        if ctx.env_type() != EnvType::Client {
            return Ok(());
        }
        let closure = void_closure(move |env, args| {
            let mut inner = JvmContext::from_env(unsafe { jni::JNIEnv::from_raw(env.get_raw()) }?);
            // MC 1.20.1-1.20.4 passes `(ItemStack, TooltipFlag, List<Component>)` (3 args),
            // whereas MC 1.20.6+/26.3+ passes `(ItemStack, Item$TooltipContext, TooltipFlag, List<Component>)` (4 args).
            let lines_idx = if args.len() >= 4 { 3 } else { 2 };
            f(&mut inner, &args[0], &args[1], &args[lines_idx])
        });
        register_static_fabric_event(
            &mut ctx.env,
            "net/fabricmc/fabric/api/client/item/v1/ItemTooltipCallback",
            "EVENT",
            "net/fabricmc/fabric/api/client/item/v1/ItemTooltipCallback",
            closure,
        )
    }
}

pub fn register_key_mapping<'local>(
    ctx: &mut JvmContext<'local>,
    key_mapping: &KeyMapping<'local>,
) -> Result<KeyMapping<'local>, FabricError> {
    if ctx.env_type() != EnvType::Client {
        return Err(FabricError::UnsupportedVersion(
            "KeyMapping registration attempted on dedicated server".to_string(),
        ));
    }
    let desc = crate::mappings::remap_descriptor(
        &mut ctx.env,
        "(Lnet/minecraft/client/KeyMapping;)Lnet/minecraft/client/KeyMapping;",
    );
    let obj = ctx.call_with_version_fallback(
        "register_key_mapping",
        |c| {
            let cls = c.find_class("net/fabricmc/fabric/api/client/keymapping/v1/KeyMappingHelper")?;
            Ok(c.env
                .call_static_method(
                    cls,
                    "registerKeyMapping",
                    &desc,
                    &[JValue::Object(&key_mapping.0)],
                )?
                .l()?)
        },
        |c| {
            let cls = c.find_class("net/fabricmc/fabric/api/client/keybinding/v1/KeyBindingHelper")?;
            Ok(c.env
                .call_static_method(
                    cls,
                    "registerKeyBinding",
                    &desc,
                    &[JValue::Object(&key_mapping.0)],
                )?
                .l()?)
        },
    )?;
    Ok(KeyMapping(obj))
}
