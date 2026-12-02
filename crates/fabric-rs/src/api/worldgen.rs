//! Worldgen biome selectors and feature / spawn modifications via Fabric Biome API (`v1`).

use std::sync::OnceLock;

use jni::objects::{JObject, JValue};

use crate::api::base::{ResourceKey, TagKey};
use crate::api::entity::{EntityType, MobCategory};
use crate::error::FabricError;
use crate::jni_cache::{call_static_method_cached, CachedStaticMethodId};
use crate::runtime::{JvmContext, McObject};

/// Vanilla world generation decoration step (`GenerationStep$Decoration`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecorationStep {
    RawGeneration,
    Lakes,
    LocalModifications,
    UndergroundStructures,
    SurfaceStructures,
    Strongholds,
    UndergroundOres,
    UndergroundDecoration,
    FluidSprings,
    VegetalDecoration,
    TopLayerModification,
}

impl DecorationStep {
    fn field_name(self) -> &'static str {
        match self {
            DecorationStep::RawGeneration => "RAW_GENERATION",
            DecorationStep::Lakes => "LAKES",
            DecorationStep::LocalModifications => "LOCAL_MODIFICATIONS",
            DecorationStep::UndergroundStructures => "UNDERGROUND_STRUCTURES",
            DecorationStep::SurfaceStructures => "SURFACE_STRUCTURES",
            DecorationStep::Strongholds => "STRONGHOLDS",
            DecorationStep::UndergroundOres => "UNDERGROUND_ORES",
            DecorationStep::UndergroundDecoration => "UNDERGROUND_DECORATION",
            DecorationStep::FluidSprings => "FLUID_SPRINGS",
            DecorationStep::VegetalDecoration => "VEGETAL_DECORATION",
            DecorationStep::TopLayerModification => "TOP_LAYER_MODIFICATION",
        }
    }

    pub fn to_java<'local>(
        self,
        ctx: &mut JvmContext<'local>,
    ) -> Result<JObject<'local>, FabricError> {
        let cls_name = "net/minecraft/world/level/levelgen/GenerationStep$Decoration";
        let desc = "Lnet/minecraft/world/level/levelgen/GenerationStep$Decoration;";
        let cls = ctx.find_class(cls_name)?;
        let mapped_field = crate::mappings::remap_field(&mut ctx.env, cls_name, self.field_name(), desc);
        let mapped_desc = crate::mappings::remap_descriptor(&mut ctx.env, desc);
        Ok(ctx
            .env
            .get_static_field(cls, &*mapped_field, &mapped_desc)?
            .l()?)
    }
}

/// Predicate builder wrapping `net.fabricmc.fabric.api.biome.v1.BiomeSelectors`.
#[repr(transparent)]
#[derive(Debug)]
pub struct BiomeSelector<'local>(pub JObject<'local>);

impl<'local> BiomeSelector<'local> {
    const CLS: &'static str = "net/fabricmc/fabric/api/biome/v1/BiomeSelectors";

    fn no_arg_selector(
        ctx: &mut JvmContext<'local>,
        cell: &'static OnceLock<CachedStaticMethodId>,
        method: &str,
    ) -> Result<Self, FabricError> {
        let obj = call_static_method_cached(
            cell,
            &mut ctx.env,
            Self::CLS,
            method,
            "()Ljava/util/function/Predicate;",
            &[],
        )?
        .l()?;
        Ok(Self(obj))
    }

    pub fn all(ctx: &mut JvmContext<'local>) -> Result<Self, FabricError> {
        static MID: OnceLock<CachedStaticMethodId> = OnceLock::new();
        Self::no_arg_selector(ctx, &MID, "all")
    }

    pub fn vanilla(ctx: &mut JvmContext<'local>) -> Result<Self, FabricError> {
        static MID: OnceLock<CachedStaticMethodId> = OnceLock::new();
        Self::no_arg_selector(ctx, &MID, "vanilla")
    }

    pub fn overworld(ctx: &mut JvmContext<'local>) -> Result<Self, FabricError> {
        static MID: OnceLock<CachedStaticMethodId> = OnceLock::new();
        Self::no_arg_selector(ctx, &MID, "foundInOverworld")
    }

    pub fn nether(ctx: &mut JvmContext<'local>) -> Result<Self, FabricError> {
        static MID: OnceLock<CachedStaticMethodId> = OnceLock::new();
        Self::no_arg_selector(ctx, &MID, "foundInTheNether")
    }

    pub fn end(ctx: &mut JvmContext<'local>) -> Result<Self, FabricError> {
        static MID: OnceLock<CachedStaticMethodId> = OnceLock::new();
        Self::no_arg_selector(ctx, &MID, "foundInTheEnd")
    }

    pub fn tag(
        ctx: &mut JvmContext<'local>,
        biome_tag: &TagKey<'local>,
    ) -> Result<Self, FabricError> {
        static MID: OnceLock<CachedStaticMethodId> = OnceLock::new();
        let obj = call_static_method_cached(
            &MID,
            &mut ctx.env,
            Self::CLS,
            "tag",
            "(Lnet/minecraft/tags/TagKey;)Ljava/util/function/Predicate;",
            &[JValue::Object(biome_tag.as_jobject())],
        )?
        .l()?;
        Ok(Self(obj))
    }
}

/// Fabric API `BiomeModifications` helpers for placing features and entity spawns.
pub struct BiomeModifications;

impl BiomeModifications {
    const CLS: &'static str = "net/fabricmc/fabric/api/biome/v1/BiomeModifications";

    pub fn add_feature<'local>(
        ctx: &mut JvmContext<'local>,
        selector: &BiomeSelector<'local>,
        step: DecorationStep,
        placed_feature_key: &ResourceKey<'local>,
    ) -> Result<(), FabricError> {
        static MID: OnceLock<CachedStaticMethodId> = OnceLock::new();
        let step_obj = step.to_java(ctx)?;
        call_static_method_cached(
            &MID,
            &mut ctx.env,
            Self::CLS,
            "addFeature",
            "(Ljava/util/function/Predicate;Lnet/minecraft/world/level/levelgen/GenerationStep$Decoration;Lnet/minecraft/resources/ResourceKey;)V",
            &[
                JValue::Object(&selector.0),
                JValue::Object(&step_obj),
                JValue::Object(placed_feature_key.as_jobject()),
            ],
        )?;
        Ok(())
    }

    pub fn add_spawn<'local>(
        ctx: &mut JvmContext<'local>,
        selector: &BiomeSelector<'local>,
        category: MobCategory,
        entity_type: &EntityType<'local>,
        weight: i32,
        min_group_size: i32,
        max_group_size: i32,
    ) -> Result<(), FabricError> {
        static MID: OnceLock<CachedStaticMethodId> = OnceLock::new();
        let cat_obj = category.to_java(ctx)?;
        call_static_method_cached(
            &MID,
            &mut ctx.env,
            Self::CLS,
            "addSpawn",
            "(Ljava/util/function/Predicate;Lnet/minecraft/world/entity/MobCategory;Lnet/minecraft/world/entity/EntityType;III)V",
            &[
                JValue::Object(&selector.0),
                JValue::Object(&cat_obj),
                JValue::Object(&entity_type.0),
                JValue::Int(weight),
                JValue::Int(min_group_size),
                JValue::Int(max_group_size),
            ],
        )?;
        Ok(())
    }
}
