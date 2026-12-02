//! Entity, `LivingEntity`, `Player`, `ServerPlayer`, `EntityType`, and attribute registration wrappers.

use std::sync::OnceLock;

use jni::objects::{JObject, JValue};

use crate::api::base::{Component, Identifier, ResourceKey};
use crate::api::gui::MenuProvider;
use crate::api::registry::{BuiltInRegistries, MobEffectInstance};
use crate::api::world::Level;
use crate::error::FabricError;
use crate::events::{create_dynamic_proxy, obj_closure};
use crate::jni_cache::{
    call_method_cached, call_static_method_cached, get_field_cached, new_object_cached,
    CachedFieldId, CachedMethodId, CachedStaticMethodId,
};
use crate::runtime::{JvmContext, McObject};

#[repr(transparent)]
#[derive(Debug)]
pub struct Entity<'local>(pub(crate) JObject<'local>);

impl<'local> Entity<'local> {
    pub fn get_level(&self, ctx: &mut JvmContext<'local>) -> Result<Level<'local>, FabricError> {
        static LEVEL_ID: OnceLock<CachedMethodId> = OnceLock::new();
        let val = call_method_cached(
            &LEVEL_ID,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/entity/Entity",
            "level",
            "()Lnet/minecraft/world/level/Level;",
            &[],
        )?;
        Ok(Level(val.l()?))
    }

    pub fn get_x(&self, ctx: &mut JvmContext<'local>) -> Result<f64, FabricError> {
        static GET_X: OnceLock<CachedMethodId> = OnceLock::new();
        Ok(call_method_cached(
            &GET_X,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/entity/Entity",
            "getX",
            "()D",
            &[],
        )?
        .d()?)
    }

    pub fn get_y(&self, ctx: &mut JvmContext<'local>) -> Result<f64, FabricError> {
        static GET_Y: OnceLock<CachedMethodId> = OnceLock::new();
        Ok(call_method_cached(
            &GET_Y,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/entity/Entity",
            "getY",
            "()D",
            &[],
        )?
        .d()?)
    }

    pub fn get_z(&self, ctx: &mut JvmContext<'local>) -> Result<f64, FabricError> {
        static GET_Z: OnceLock<CachedMethodId> = OnceLock::new();
        Ok(call_method_cached(
            &GET_Z,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/entity/Entity",
            "getZ",
            "()D",
            &[],
        )?
        .d()?)
    }

    pub fn is_shift_key_down(&self, ctx: &mut JvmContext<'local>) -> Result<bool, FabricError> {
        static MID: OnceLock<CachedMethodId> = OnceLock::new();
        Ok(call_method_cached(
            &MID,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/entity/Entity",
            "isShiftKeyDown",
            "()Z",
            &[],
        )?
        .z()?)
    }
}

impl<'local> AsRef<JObject<'local>> for Entity<'local> {
    fn as_ref(&self) -> &JObject<'local> {
        &self.0
    }
}

impl<'local> McObject<'local> for Entity<'local> {
    const JAVA_CLASS: &'static str = "net/minecraft/world/entity/Entity";
    fn from_jobject(obj: JObject<'local>) -> Self {
        Self(obj)
    }
}

#[repr(transparent)]
#[derive(Debug)]
pub struct LivingEntity<'local>(pub(crate) JObject<'local>);

impl<'local> LivingEntity<'local> {
    /// Applies a [`MobEffectInstance`] (`LivingEntity.addEffect`).
    pub fn add_effect(
        &self,
        ctx: &mut JvmContext<'local>,
        effect: &MobEffectInstance<'local>,
    ) -> Result<bool, FabricError> {
        static MID: OnceLock<CachedMethodId> = OnceLock::new();
        Ok(call_method_cached(
            &MID,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/entity/LivingEntity",
            "addEffect",
            "(Lnet/minecraft/world/effect/MobEffectInstance;)Z",
            &[JValue::Object(effect.as_jobject())],
        )?
        .z()?)
    }
}

impl<'local> AsRef<JObject<'local>> for LivingEntity<'local> {
    fn as_ref(&self) -> &JObject<'local> {
        &self.0
    }
}

impl<'local> McObject<'local> for LivingEntity<'local> {
    const JAVA_CLASS: &'static str = "net/minecraft/world/entity/LivingEntity";
    fn from_jobject(obj: JObject<'local>) -> Self {
        Self(obj)
    }
}

#[repr(transparent)]
#[derive(Debug)]
pub struct Player<'local>(pub(crate) JObject<'local>);

impl<'local> Player<'local> {
    pub fn send_message(
        &self,
        ctx: &mut JvmContext<'local>,
        msg: &str,
    ) -> Result<(), FabricError> {
        self.send_actionbar(ctx, msg, false)
    }

    pub fn send_actionbar(
        &self,
        ctx: &mut JvmContext<'local>,
        msg: &str,
        overlay: bool,
    ) -> Result<(), FabricError> {
        let comp = Component::literal(ctx, msg)?;
        static HAS_DISPLAY_CLIENT_MSG: OnceLock<bool> = OnceLock::new();
        static SEND_MSG: OnceLock<CachedMethodId> = OnceLock::new();
        static SEND_OV: OnceLock<CachedMethodId> = OnceLock::new();
        const DISP_DESC: &str = "(Lnet/minecraft/network/chat/Component;Z)V";
        let has_display_msg = crate::jni_cache::has_method_cached(
            &HAS_DISPLAY_CLIENT_MSG,
            &mut ctx.env,
            "net/minecraft/world/entity/player/Player",
            "displayClientMessage",
            DISP_DESC,
        );
        if (!overlay || !ctx.has_class("net/minecraft/client/DeltaTracker")) && has_display_msg {
            call_method_cached(
                &SEND_MSG,
                &mut ctx.env,
                &self.0,
                "net/minecraft/world/entity/player/Player",
                "displayClientMessage",
                DISP_DESC,
                &[
                    JValue::Object(comp.as_jobject()),
                    JValue::Bool(u8::from(overlay)),
                ],
            )?;
            return Ok(());
        }
        ctx.call_with_version_fallback(
            "Player::send_actionbar",
            |c| {
                call_method_cached(
                    &SEND_OV,
                    &mut c.env,
                    &self.0,
                    "net/minecraft/world/entity/player/Player",
                    "sendOverlayMessage",
                    "(Lnet/minecraft/network/chat/Component;)V",
                    &[JValue::Object(comp.as_jobject())],
                )?;
                Ok(())
            },
            |c| {
                let comp2 = Component::literal(c, msg)?;
                call_method_cached(
                    &SEND_MSG,
                    &mut c.env,
                    &self.0,
                    "net/minecraft/world/entity/player/Player",
                    "displayClientMessage",
                    DISP_DESC,
                    &[
                        JValue::Object(comp2.as_jobject()),
                        JValue::Bool(u8::from(overlay)),
                    ],
                )?;
                Ok(())
            },
        )
    }

    pub fn is_shift_key_down(&self, ctx: &mut JvmContext<'local>) -> Result<bool, FabricError> {
        static MID: OnceLock<CachedMethodId> = OnceLock::new();
        Ok(call_method_cached(
            &MID,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/entity/Entity",
            "isShiftKeyDown",
            "()Z",
            &[],
        )?
        .z()?)
    }

    pub fn is_creative(&self, ctx: &mut JvmContext<'local>) -> Result<bool, FabricError> {
        static MID: OnceLock<CachedMethodId> = OnceLock::new();
        Ok(call_method_cached(
            &MID,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/entity/player/Player",
            "isCreative",
            "()Z",
            &[],
        )?
        .z()?)
    }

    pub fn may_build(&self, ctx: &mut JvmContext<'local>) -> Result<bool, FabricError> {
        static MID: OnceLock<CachedMethodId> = OnceLock::new();
        Ok(call_method_cached(
            &MID,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/entity/player/Player",
            "mayBuild",
            "()Z",
            &[],
        )?
        .z()?)
    }

    pub fn get_item_in_hand(
        &self,
        ctx: &mut JvmContext<'local>,
        hand: crate::api::world::InteractionHand,
    ) -> Result<crate::api::world::ItemStack<'local>, FabricError> {
        static MID: OnceLock<CachedMethodId> = OnceLock::new();
        let h_obj = hand.to_java(ctx)?;
        let obj = call_method_cached(
            &MID,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/entity/LivingEntity",
            "getItemInHand",
            "(Lnet/minecraft/world/InteractionHand;)Lnet/minecraft/world/item/ItemStack;",
            &[JValue::Object(&h_obj)],
        )?
        .l()?;
        Ok(crate::api::world::ItemStack::from_jobject(obj))
    }

    pub fn set_item_in_hand(
        &self,
        ctx: &mut JvmContext<'local>,
        hand: crate::api::world::InteractionHand,
        stack: &crate::api::world::ItemStack<'local>,
    ) -> Result<(), FabricError> {
        static MID: OnceLock<CachedMethodId> = OnceLock::new();
        let h_obj = hand.to_java(ctx)?;
        call_method_cached(
            &MID,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/entity/LivingEntity",
            "setItemInHand",
            "(Lnet/minecraft/world/InteractionHand;Lnet/minecraft/world/item/ItemStack;)V",
            &[JValue::Object(&h_obj), JValue::Object(stack.as_jobject())],
        )?;
        Ok(())
    }

    pub fn give_or_drop(
        &self,
        ctx: &mut JvmContext<'local>,
        stack: &crate::api::world::ItemStack<'local>,
    ) -> Result<(), FabricError> {
        static GET_INV: OnceLock<CachedMethodId> = OnceLock::new();
        let inv = call_method_cached(
            &GET_INV,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/entity/player/Player",
            "getInventory",
            "()Lnet/minecraft/world/entity/player/Inventory;",
            &[],
        )?
        .l()?;
        static ADD_ITEM: OnceLock<CachedMethodId> = OnceLock::new();
        ctx.call_with_version_fallback(
            "Player::give_or_drop",
            |c| {
                call_method_cached(
                    &ADD_ITEM,
                    &mut c.env,
                    &inv,
                    "net/minecraft/world/entity/player/Inventory",
                    "placeItemBackInInventory",
                    "(Lnet/minecraft/world/item/ItemStack;)V",
                    &[JValue::Object(stack.as_jobject())],
                )?;
                Ok(())
            },
            |c| {
                let sp = c.borrow::<ServerPlayer>(&self.0);
                let _ = sp.give_item(c, stack)?;
                Ok(())
            },
        )
    }
}

impl<'local> AsRef<JObject<'local>> for Player<'local> {
    fn as_ref(&self) -> &JObject<'local> {
        &self.0
    }
}

impl<'local> McObject<'local> for Player<'local> {
    const JAVA_CLASS: &'static str = "net/minecraft/world/entity/player/Player";
    fn from_jobject(obj: JObject<'local>) -> Self {
        Self(obj)
    }
}

#[repr(transparent)]
#[derive(Debug)]
pub struct ServerPlayer<'local>(pub(crate) JObject<'local>);

impl<'local> ServerPlayer<'local> {
    pub fn send_system_message(
        &self,
        ctx: &mut JvmContext<'local>,
        msg: &str,
    ) -> Result<(), FabricError> {
        let comp = Component::literal(ctx, msg)?;
        static SEND_SYS: OnceLock<CachedMethodId> = OnceLock::new();
        call_method_cached(
            &SEND_SYS,
            &mut ctx.env,
            &self.0,
            "net/minecraft/server/level/ServerPlayer",
            "sendSystemMessage",
            "(Lnet/minecraft/network/chat/Component;)V",
            &[JValue::Object(comp.as_jobject())],
        )?;
        Ok(())
    }

    pub fn give_item(
        &self,
        ctx: &mut JvmContext<'local>,
        stack: &crate::api::world::ItemStack<'local>,
    ) -> Result<bool, FabricError> {
        static GET_INV: OnceLock<CachedMethodId> = OnceLock::new();
        let inv = call_method_cached(
            &GET_INV,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/entity/player/Player",
            "getInventory",
            "()Lnet/minecraft/world/entity/player/Inventory;",
            &[],
        )?
        .l()?;
        static ADD_ITEM: OnceLock<CachedMethodId> = OnceLock::new();
        Ok(call_method_cached(
            &ADD_ITEM,
            &mut ctx.env,
            &inv,
            "net/minecraft/world/entity/player/Inventory",
            "add",
            "(Lnet/minecraft/world/item/ItemStack;)Z",
            &[JValue::Object(stack.as_jobject())],
        )?
        .z()?)
    }

    /// Opens a [`MenuProvider`] (`SimpleMenuProvider`) for this player via `ServerPlayer.openMenu`,
    /// returning the assigned container ID or `-1` if opening was cancelled.
    pub fn open_menu(
        &self,
        ctx: &mut JvmContext<'local>,
        provider: &MenuProvider<'local>,
    ) -> Result<i32, FabricError> {
        static OPEN_ID: OnceLock<CachedMethodId> = OnceLock::new();
        let opt = call_method_cached(
            &OPEN_ID,
            &mut ctx.env,
            &self.0,
            "net/minecraft/server/level/ServerPlayer",
            "openMenu",
            "(Lnet/minecraft/world/MenuProvider;)Ljava/util/OptionalInt;",
            &[JValue::Object(provider.as_jobject())],
        )?
        .l()?;
        static OR_ELSE: OnceLock<CachedMethodId> = OnceLock::new();
        Ok(call_method_cached(
            &OR_ELSE,
            &mut ctx.env,
            &opt,
            "java/util/OptionalInt",
            "orElse",
            "(I)I",
            &[JValue::Int(-1)],
        )?
        .i()?)
    }
}

impl<'local> AsRef<JObject<'local>> for ServerPlayer<'local> {
    fn as_ref(&self) -> &JObject<'local> {
        &self.0
    }
}

impl<'local> McObject<'local> for ServerPlayer<'local> {
    const JAVA_CLASS: &'static str = "net/minecraft/server/level/ServerPlayer";
    fn from_jobject(obj: JObject<'local>) -> Self {
        Self(obj)
    }
}

#[repr(transparent)]
#[derive(Debug)]
pub struct EntityType<'local>(pub(crate) JObject<'local>);

impl<'local> AsRef<JObject<'local>> for EntityType<'local> {
    fn as_ref(&self) -> &JObject<'local> {
        &self.0
    }
}

impl<'local> McObject<'local> for EntityType<'local> {
    const JAVA_CLASS: &'static str = "net/minecraft/world/entity/EntityType";
    fn from_jobject(obj: JObject<'local>) -> Self {
        Self(obj)
    }
}

pub struct EntityAttributeRegistry;

impl EntityAttributeRegistry {
    pub fn register<'local>(
        ctx: &mut JvmContext<'local>,
        entity_type: &EntityType<'local>,
        builder: &JObject<'local>,
    ) -> Result<(), FabricError> {
        static REG_ATTR: OnceLock<CachedStaticMethodId> = OnceLock::new();
        let cls = "net/fabricmc/fabric/api/object/builder/v1/entity/FabricDefaultAttributeRegistry";
        let desc = "(Lnet/minecraft/world/entity/EntityType;Lnet/minecraft/world/entity/ai/attributes/AttributeSupplier$Builder;)V";
        let mid = CachedStaticMethodId::get_or_resolve(&REG_ATTR, &mut ctx.env, cls, "register", desc)?;
        let jcls = ctx.find_class(cls)?;
        unsafe {
            ctx.env.call_static_method_unchecked(
                &jcls,
                mid.as_jstatic_method_id(),
                jni::signature::ReturnType::Primitive(jni::signature::Primitive::Void),
                &[
                    JValue::Object(entity_type.as_jobject()).as_jni(),
                    JValue::Object(builder).as_jni(),
                ],
            )?;
        }
        Ok(())
    }
}

/// Vanilla spawn category enum (`net.minecraft.world.entity.MobCategory`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MobCategory {
    Monster,
    Creature,
    Ambient,
    Axolotls,
    UndergroundWaterCreature,
    WaterCreature,
    WaterAmbient,
    Misc,
}

impl MobCategory {
    fn field_name(self) -> &'static str {
        match self {
            MobCategory::Monster => "MONSTER",
            MobCategory::Creature => "CREATURE",
            MobCategory::Ambient => "AMBIENT",
            MobCategory::Axolotls => "AXOLOTLS",
            MobCategory::UndergroundWaterCreature => "UNDERGROUND_WATER_CREATURE",
            MobCategory::WaterCreature => "WATER_CREATURE",
            MobCategory::WaterAmbient => "WATER_AMBIENT",
            MobCategory::Misc => "MISC",
        }
    }

    pub fn to_java<'local>(
        self,
        ctx: &mut JvmContext<'local>,
    ) -> Result<JObject<'local>, FabricError> {
        let cls_name = "net/minecraft/world/entity/MobCategory";
        let desc = "Lnet/minecraft/world/entity/MobCategory;";
        let cls = ctx.find_class(cls_name)?;
        let mf = crate::mappings::remap_field(&mut ctx.env, cls_name, self.field_name(), desc);
        let md = crate::mappings::remap_descriptor(&mut ctx.env, desc);
        Ok(ctx.env.get_static_field(cls, &*mf, &md)?.l()?)
    }
}

/// Fluent wrapper for `net.minecraft.world.entity.EntityType$Builder`.
#[repr(transparent)]
#[derive(Debug)]
pub struct EntityTypeBuilder<'local>(pub JObject<'local>);

impl<'local> EntityTypeBuilder<'local> {
    const CLS: &'static str = "net/minecraft/world/entity/EntityType$Builder";

    fn chain(
        self,
        ctx: &mut JvmContext<'local>,
        cell: &'static OnceLock<CachedMethodId>,
        method: &str,
        desc: &str,
        args: &[JValue],
    ) -> Result<Self, FabricError> {
        let obj = call_method_cached(cell, &mut ctx.env, &self.0, Self::CLS, method, desc, args)?.l()?;
        Ok(Self(obj))
    }

    /// Creates a new `EntityType$Builder` driven by a Rust entity factory closure.
    pub fn of<F>(
        ctx: &mut JvmContext<'local>,
        category: MobCategory,
        mut factory: F,
    ) -> Result<Self, FabricError>
    where
        F: for<'a> FnMut(
                &mut JvmContext<'a>,
                &EntityType<'a>,
                &Level<'a>,
            ) -> Result<Entity<'a>, FabricError>
            + Send
            + 'static,
    {
        let closure = obj_closure(move |env: &mut jni::JNIEnv, args: &[JObject]| {
            let mut inner = JvmContext::from_env(unsafe { jni::JNIEnv::from_raw(env.get_raw()) }?);
            let etype = inner.borrow::<EntityType>(&args[0]);
            let lvl = inner.borrow::<Level>(&args[1]);
            Ok(factory(&mut inner, &etype, &lvl)?.0)
        });
        let factory_proxy = create_dynamic_proxy(
            &mut ctx.env,
            "net/minecraft/world/entity/EntityType$EntityFactory",
            closure,
        )?;
        let cat_obj = category.to_java(ctx)?;
        static OF_ID: OnceLock<CachedStaticMethodId> = OnceLock::new();
        let builder = call_static_method_cached(
            &OF_ID,
            &mut ctx.env,
            Self::CLS,
            "of",
            "(Lnet/minecraft/world/entity/EntityType$EntityFactory;Lnet/minecraft/world/entity/MobCategory;)Lnet/minecraft/world/entity/EntityType$Builder;",
            &[JValue::Object(&factory_proxy), JValue::Object(&cat_obj)],
        )?
        .l()?;
        Ok(Self(builder))
    }

    /// Creates a builder with no spawnable entity factory (`EntityType$Builder.createNothing`).
    pub fn create_nothing(
        ctx: &mut JvmContext<'local>,
        category: MobCategory,
    ) -> Result<Self, FabricError> {
        let cat_obj = category.to_java(ctx)?;
        static MID: OnceLock<CachedStaticMethodId> = OnceLock::new();
        let builder = call_static_method_cached(
            &MID,
            &mut ctx.env,
            Self::CLS,
            "createNothing",
            "(Lnet/minecraft/world/entity/MobCategory;)Lnet/minecraft/world/entity/EntityType$Builder;",
            &[JValue::Object(&cat_obj)],
        )?
        .l()?;
        Ok(Self(builder))
    }

    pub fn sized(self, ctx: &mut JvmContext<'local>, width: f32, height: f32) -> Result<Self, FabricError> {
        static MID: OnceLock<CachedMethodId> = OnceLock::new();
        self.chain(
            ctx,
            &MID,
            "sized",
            "(FF)Lnet/minecraft/world/entity/EntityType$Builder;",
            &[JValue::Float(width), JValue::Float(height)],
        )
    }

    pub fn client_tracking_range(
        self,
        ctx: &mut JvmContext<'local>,
        chunks: i32,
    ) -> Result<Self, FabricError> {
        static MID: OnceLock<CachedMethodId> = OnceLock::new();
        self.chain(
            ctx,
            &MID,
            "clientTrackingRange",
            "(I)Lnet/minecraft/world/entity/EntityType$Builder;",
            &[JValue::Int(chunks)],
        )
    }

    pub fn update_interval(
        self,
        ctx: &mut JvmContext<'local>,
        ticks: i32,
    ) -> Result<Self, FabricError> {
        static MID: OnceLock<CachedMethodId> = OnceLock::new();
        self.chain(
            ctx,
            &MID,
            "updateInterval",
            "(I)Lnet/minecraft/world/entity/EntityType$Builder;",
            &[JValue::Int(ticks)],
        )
    }

    pub fn fire_immune(self, ctx: &mut JvmContext<'local>) -> Result<Self, FabricError> {
        static MID: OnceLock<CachedMethodId> = OnceLock::new();
        self.chain(
            ctx,
            &MID,
            "fireImmune",
            "()Lnet/minecraft/world/entity/EntityType$Builder;",
            &[],
        )
    }

    pub fn no_summon(self, ctx: &mut JvmContext<'local>) -> Result<Self, FabricError> {
        static MID: OnceLock<CachedMethodId> = OnceLock::new();
        self.chain(
            ctx,
            &MID,
            "noSummon",
            "()Lnet/minecraft/world/entity/EntityType$Builder;",
            &[],
        )
    }

    pub fn no_save(self, ctx: &mut JvmContext<'local>) -> Result<Self, FabricError> {
        static MID: OnceLock<CachedMethodId> = OnceLock::new();
        self.chain(
            ctx,
            &MID,
            "noSave",
            "()Lnet/minecraft/world/entity/EntityType$Builder;",
            &[],
        )
    }

    /// Builds the `EntityType`, adapting `ResourceKey<EntityType>` (`1.21.2+`/`26.3+`)
    /// vs `String` (`1.20.1–1.21.1`) automatically.
    pub fn build(
        self,
        ctx: &mut JvmContext<'local>,
        id: &Identifier,
    ) -> Result<EntityType<'local>, FabricError> {
        let reg_key = BuiltInRegistries::key(ctx, "ENTITY_TYPE")?;
        let key = ResourceKey::create(ctx, &reg_key, id)?;
        let obj = ctx.call_with_version_fallback(
            "EntityTypeBuilder::build",
            |c| {
                static BUILD_RK: OnceLock<CachedMethodId> = OnceLock::new();
                Ok(call_method_cached(
                    &BUILD_RK,
                    &mut c.env,
                    &self.0,
                    Self::CLS,
                    "build",
                    "(Lnet/minecraft/resources/ResourceKey;)Lnet/minecraft/world/entity/EntityType;",
                    &[JValue::Object(key.as_jobject())],
                )?
                .l()?)
            },
            |c| {
                static BUILD_STR: OnceLock<CachedMethodId> = OnceLock::new();
                let id_str = c.new_string(&id.to_string())?;
                Ok(call_method_cached(
                    &BUILD_STR,
                    &mut c.env,
                    &self.0,
                    Self::CLS,
                    "build",
                    "(Ljava/lang/String;)Lnet/minecraft/world/entity/EntityType;",
                    &[JValue::Object(&id_str.into())],
                )?
                .l()?)
            },
        )?;
        Ok(EntityType(obj))
    }
}

/// Wrapper for `net.minecraft.world.entity.ai.goal.Goal`.
#[repr(transparent)]
#[derive(Debug)]
pub struct Goal<'local>(pub JObject<'local>);

impl<'local> Goal<'local> {
    pub fn float_goal(ctx: &mut JvmContext<'local>, mob: &Mob<'local>) -> Result<Self, FabricError> {
        static CTOR: OnceLock<CachedMethodId> = OnceLock::new();
        Ok(Self(new_object_cached(
            &CTOR,
            &mut ctx.env,
            "net/minecraft/world/entity/ai/goal/FloatGoal",
            "(Lnet/minecraft/world/entity/Mob;)V",
            &[JValue::Object(mob.as_jobject())],
        )?))
    }

    pub fn look_at_player(
        ctx: &mut JvmContext<'local>,
        mob: &Mob<'local>,
        look_distance: f32,
    ) -> Result<Self, FabricError> {
        let player_cls = ctx.find_class("net/minecraft/world/entity/player/Player")?;
        let player_cls_obj: JObject = player_cls.into();
        static CTOR: OnceLock<CachedMethodId> = OnceLock::new();
        Ok(Self(new_object_cached(
            &CTOR,
            &mut ctx.env,
            "net/minecraft/world/entity/ai/goal/LookAtPlayerGoal",
            "(Lnet/minecraft/world/entity/Mob;Ljava/lang/Class;F)V",
            &[
                JValue::Object(mob.as_jobject()),
                JValue::Object(&player_cls_obj),
                JValue::Float(look_distance),
            ],
        )?))
    }

    pub fn random_look_around(
        ctx: &mut JvmContext<'local>,
        mob: &Mob<'local>,
    ) -> Result<Self, FabricError> {
        static CTOR: OnceLock<CachedMethodId> = OnceLock::new();
        Ok(Self(new_object_cached(
            &CTOR,
            &mut ctx.env,
            "net/minecraft/world/entity/ai/goal/RandomLookAroundGoal",
            "(Lnet/minecraft/world/entity/Mob;)V",
            &[JValue::Object(mob.as_jobject())],
        )?))
    }

    pub fn panic(
        ctx: &mut JvmContext<'local>,
        mob: &PathfinderMob<'local>,
        speed_modifier: f64,
    ) -> Result<Self, FabricError> {
        static CTOR: OnceLock<CachedMethodId> = OnceLock::new();
        Ok(Self(new_object_cached(
            &CTOR,
            &mut ctx.env,
            "net/minecraft/world/entity/ai/goal/PanicGoal",
            "(Lnet/minecraft/world/entity/PathfinderMob;D)V",
            &[
                JValue::Object(mob.as_jobject()),
                JValue::Double(speed_modifier),
            ],
        )?))
    }

    pub fn water_avoiding_random_stroll(
        ctx: &mut JvmContext<'local>,
        mob: &PathfinderMob<'local>,
        speed_modifier: f64,
    ) -> Result<Self, FabricError> {
        static CTOR: OnceLock<CachedMethodId> = OnceLock::new();
        Ok(Self(new_object_cached(
            &CTOR,
            &mut ctx.env,
            "net/minecraft/world/entity/ai/goal/WaterAvoidingRandomStrollGoal",
            "(Lnet/minecraft/world/entity/PathfinderMob;D)V",
            &[
                JValue::Object(mob.as_jobject()),
                JValue::Double(speed_modifier),
            ],
        )?))
    }

    pub fn melee_attack(
        ctx: &mut JvmContext<'local>,
        mob: &PathfinderMob<'local>,
        speed_modifier: f64,
        following_target_even_if_not_seen: bool,
    ) -> Result<Self, FabricError> {
        static CTOR: OnceLock<CachedMethodId> = OnceLock::new();
        Ok(Self(new_object_cached(
            &CTOR,
            &mut ctx.env,
            "net/minecraft/world/entity/ai/goal/MeleeAttackGoal",
            "(Lnet/minecraft/world/entity/PathfinderMob;DZ)V",
            &[
                JValue::Object(mob.as_jobject()),
                JValue::Double(speed_modifier),
                JValue::Bool(u8::from(following_target_even_if_not_seen)),
            ],
        )?))
    }
}

impl<'local> AsRef<JObject<'local>> for Goal<'local> {
    fn as_ref(&self) -> &JObject<'local> {
        &self.0
    }
}

impl<'local> McObject<'local> for Goal<'local> {
    const JAVA_CLASS: &'static str = "net/minecraft/world/entity/ai/goal/Goal";
    fn from_jobject(obj: JObject<'local>) -> Self {
        Self(obj)
    }
}

/// Wrapper for `net.minecraft.world.entity.ai.goal.GoalSelector`.
#[repr(transparent)]
#[derive(Debug)]
pub struct GoalSelector<'local>(pub JObject<'local>);

impl<'local> GoalSelector<'local> {
    pub fn add_goal(
        &self,
        ctx: &mut JvmContext<'local>,
        priority: i32,
        goal: &Goal<'local>,
    ) -> Result<(), FabricError> {
        static MID: OnceLock<CachedMethodId> = OnceLock::new();
        call_method_cached(
            &MID,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/entity/ai/goal/GoalSelector",
            "addGoal",
            "(ILnet/minecraft/world/entity/ai/goal/Goal;)V",
            &[JValue::Int(priority), JValue::Object(&goal.0)],
        )?;
        Ok(())
    }
}

impl<'local> AsRef<JObject<'local>> for GoalSelector<'local> {
    fn as_ref(&self) -> &JObject<'local> {
        &self.0
    }
}

impl<'local> McObject<'local> for GoalSelector<'local> {
    const JAVA_CLASS: &'static str = "net/minecraft/world/entity/ai/goal/GoalSelector";
    fn from_jobject(obj: JObject<'local>) -> Self {
        Self(obj)
    }
}

/// Wrapper for `net.minecraft.world.entity.Mob`.
#[repr(transparent)]
#[derive(Debug)]
pub struct Mob<'local>(pub(crate) JObject<'local>);

impl<'local> Mob<'local> {
    const CLS: &'static str = "net/minecraft/world/entity/Mob";

    pub fn goal_selector(&self, ctx: &mut JvmContext<'local>) -> Result<GoalSelector<'local>, FabricError> {
        static FID: OnceLock<CachedFieldId> = OnceLock::new();
        let obj = get_field_cached(
            &FID,
            &mut ctx.env,
            &self.0,
            Self::CLS,
            "goalSelector",
            "Lnet/minecraft/world/entity/ai/goal/GoalSelector;",
        )?
        .l()?;
        Ok(GoalSelector(obj))
    }

    pub fn target_selector(
        &self,
        ctx: &mut JvmContext<'local>,
    ) -> Result<GoalSelector<'local>, FabricError> {
        static FID: OnceLock<CachedFieldId> = OnceLock::new();
        let obj = get_field_cached(
            &FID,
            &mut ctx.env,
            &self.0,
            Self::CLS,
            "targetSelector",
            "Lnet/minecraft/world/entity/ai/goal/GoalSelector;",
        )?
        .l()?;
        Ok(GoalSelector(obj))
    }

    pub fn set_target(
        &self,
        ctx: &mut JvmContext<'local>,
        target: Option<&LivingEntity<'local>>,
    ) -> Result<(), FabricError> {
        static MID: OnceLock<CachedMethodId> = OnceLock::new();
        let null_obj = JObject::null();
        let target_obj = target.map(|t| t.as_jobject()).unwrap_or(&null_obj);
        call_method_cached(
            &MID,
            &mut ctx.env,
            &self.0,
            Self::CLS,
            "setTarget",
            "(Lnet/minecraft/world/entity/LivingEntity;)V",
            &[JValue::Object(target_obj)],
        )?;
        Ok(())
    }

    pub fn borrow_living(&self) -> crate::runtime::Borrowed<'_, 'local, LivingEntity<'local>> {
        crate::runtime::Borrowed::new(&self.0)
    }
}

impl<'local> AsRef<JObject<'local>> for Mob<'local> {
    fn as_ref(&self) -> &JObject<'local> {
        &self.0
    }
}

impl<'local> McObject<'local> for Mob<'local> {
    const JAVA_CLASS: &'static str = "net/minecraft/world/entity/Mob";
    fn from_jobject(obj: JObject<'local>) -> Self {
        Self(obj)
    }
}

/// Wrapper for `net.minecraft.world.entity.PathfinderMob`.
#[repr(transparent)]
#[derive(Debug)]
pub struct PathfinderMob<'local>(pub(crate) JObject<'local>);

impl<'local> PathfinderMob<'local> {
    pub fn borrow_mob(&self) -> crate::runtime::Borrowed<'_, 'local, Mob<'local>> {
        crate::runtime::Borrowed::new(&self.0)
    }
}

impl<'local> AsRef<JObject<'local>> for PathfinderMob<'local> {
    fn as_ref(&self) -> &JObject<'local> {
        &self.0
    }
}

impl<'local> McObject<'local> for PathfinderMob<'local> {
    const JAVA_CLASS: &'static str = "net/minecraft/world/entity/PathfinderMob";
    fn from_jobject(obj: JObject<'local>) -> Self {
        Self(obj)
    }
}
