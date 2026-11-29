//! Client-only rendering, model loading, key mapping, and tooltip helpers (`EnvType::Client`).

use std::sync::OnceLock;

use jni::objects::{JObject, JValue};

use crate::api::base::Identifier;
use crate::api::registry::BlockEntityType;
use crate::api::world::{Axis, BlockState, Direction, ItemStack, Level};
use crate::error::FabricError;
use crate::events::{register_static_fabric_event, void_closure};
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

pub struct RenderHelpers;

impl RenderHelpers {
    pub fn cutout_moving_block<'local>(
        ctx: &mut JvmContext<'local>,
    ) -> Result<JObject<'local>, FabricError> {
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

    pub fn submit_block_model<'local>(
        ctx: &mut JvmContext<'local>,
        collector: &JObject<'local>,
        pose_stack: &PoseStack<'local>,
        render_type: &JObject<'local>,
        parts_list: &JObject<'local>,
        light_coords: i32,
        overlay_coords: i32,
    ) -> Result<(), FabricError> {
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

    pub fn extract_base_render_state<'local>(
        ctx: &mut JvmContext<'local>,
        be: &JObject<'local>,
        render_state: &JObject<'local>,
        crumbling: &JObject<'local>,
    ) -> Result<(), FabricError> {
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
        let am = MinecraftClient::get_atlas_manager(ctx)?
            .ok_or_else(|| FabricError::UnsupportedVersion("Not on client".into()))?;
        let atlas_cls = ctx.find_class("net/minecraft/client/renderer/texture/TextureAtlas")?;
        let ident_cls = crate::api::base::identifier_java_class(ctx);
        let blocks_atlas = ctx
            .env
            .get_static_field(&atlas_cls, "LOCATION_BLOCKS", &format!("L{ident_cls};"))?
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
            let mat_baked = new_object_cached(
                &MAT_BAKED_CTOR,
                &mut ctx.env,
                "net/minecraft/client/resources/model/sprite/Material$Baked",
                "(Lnet/minecraft/client/renderer/texture/TextureAtlasSprite;Z)V",
                &[JValue::Object(q.sprite), JValue::Bool(0)],
            )?;
            let dir_obj = q.dir.to_java(ctx)?;
            let mat_info = call_static_method_cached(
                &MAT_INFO_OF,
                &mut ctx.env,
                "net/minecraft/client/resources/model/geometry/BakedQuad$MaterialInfo",
                "of",
                "(Lnet/minecraft/client/resources/model/sprite/Material$Baked;Lcom/mojang/blaze3d/platform/Transparency;ILnet/minecraft/core/Direction;I)Lnet/minecraft/client/resources/model/geometry/BakedQuad$MaterialInfo;",
                &[
                    JValue::Object(&mat_baked),
                    JValue::Object(&transp_transparent),
                    JValue::Int(-1),
                    JValue::Object(&dir_obj),
                    JValue::Int(q.light_emission),
                ],
            )?
            .l()?;

            let p0 = new_object_cached(&VEC3_CTOR, &mut ctx.env, "org/joml/Vector3f", "(FFF)V", &[JValue::Float(q.pos[0][0]), JValue::Float(q.pos[0][1]), JValue::Float(q.pos[0][2])])?;
            let p1 = new_object_cached(&VEC3_CTOR, &mut ctx.env, "org/joml/Vector3f", "(FFF)V", &[JValue::Float(q.pos[1][0]), JValue::Float(q.pos[1][1]), JValue::Float(q.pos[1][2])])?;
            let p2 = new_object_cached(&VEC3_CTOR, &mut ctx.env, "org/joml/Vector3f", "(FFF)V", &[JValue::Float(q.pos[2][0]), JValue::Float(q.pos[2][1]), JValue::Float(q.pos[2][2])])?;
            let p3 = new_object_cached(&VEC3_CTOR, &mut ctx.env, "org/joml/Vector3f", "(FFF)V", &[JValue::Float(q.pos[3][0]), JValue::Float(q.pos[3][1]), JValue::Float(q.pos[3][2])])?;

            let uv0 = call_static_method_cached(&UV_PACK, &mut ctx.env, "net/minecraft/client/model/geom/builders/UVPair", "pack", "(FF)J", &[JValue::Float(q.uv[0][0]), JValue::Float(q.uv[0][1])])?.j()?;
            let uv1 = call_static_method_cached(&UV_PACK, &mut ctx.env, "net/minecraft/client/model/geom/builders/UVPair", "pack", "(FF)J", &[JValue::Float(q.uv[1][0]), JValue::Float(q.uv[1][1])])?.j()?;
            let uv2 = call_static_method_cached(&UV_PACK, &mut ctx.env, "net/minecraft/client/model/geom/builders/UVPair", "pack", "(FF)J", &[JValue::Float(q.uv[2][0]), JValue::Float(q.uv[2][1])])?.j()?;
            let uv3 = call_static_method_cached(&UV_PACK, &mut ctx.env, "net/minecraft/client/model/geom/builders/UVPair", "pack", "(FF)J", &[JValue::Float(q.uv[3][0]), JValue::Float(q.uv[3][1])])?.j()?;

            let bquad = new_object_cached(
                &QUAD_CTOR,
                &mut ctx.env,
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

            call_method_cached(
                &ADD_UNCULLED,
                &mut ctx.env,
                &builder,
                "net/minecraft/client/resources/model/geometry/QuadCollection$Builder",
                "addUnculledFace",
                "(Lnet/minecraft/client/resources/model/geometry/BakedQuad;)Lnet/minecraft/client/resources/model/geometry/QuadCollection$Builder;",
                &[JValue::Object(&bquad)],
            )?;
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

pub struct BlockColorRegistry;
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
    let helper = if ctx.has_class("net/fabricmc/fabric/api/client/keymapping/v1/KeyMappingHelper") {
        "net/fabricmc/fabric/api/client/keymapping/v1/KeyMappingHelper"
    } else {
        "net/fabricmc/fabric/api/client/keybinding/v1/KeyBindingHelper"
    };
    let cls = ctx.find_class(helper)?;
    let desc = crate::mappings::remap_descriptor(
        &mut ctx.env,
        "(Lnet/minecraft/client/KeyMapping;)Lnet/minecraft/client/KeyMapping;",
    );
    let obj = ctx
        .env
        .call_static_method(
            cls,
            "registerKeyBinding",
            &desc,
            &[JValue::Object(&key_mapping.0)],
        )
        .or_else(|_| -> Result<_, FabricError> {
            let _ = ctx.env.exception_clear();
            let cls2 = ctx.find_class(helper)?;
            Ok(ctx.env.call_static_method(
                cls2,
                "registerKeyMapping",
                &desc,
                &[JValue::Object(&key_mapping.0)],
            )?)
        })?
        .l()?;
    Ok(KeyMapping(obj))
}
