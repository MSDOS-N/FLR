//! Entity, `LivingEntity`, `Player`, `ServerPlayer`, `EntityType`, and attribute registration wrappers.

use std::sync::OnceLock;

use jni::objects::{JObject, JValue};

use crate::api::base::Component;
use crate::api::world::Level;
use crate::error::FabricError;
use crate::jni_cache::{call_method_cached, CachedMethodId, CachedStaticMethodId};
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
        if call_method_cached(
            &SEND_OV,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/entity/player/Player",
            "sendOverlayMessage",
            "(Lnet/minecraft/network/chat/Component;)V",
            &[JValue::Object(comp.as_jobject())],
        )
        .is_ok()
        {
            return Ok(());
        }
        let _ = ctx.env.exception_clear();
        let comp2 = Component::literal(ctx, msg)?;
        call_method_cached(
            &SEND_MSG,
            &mut ctx.env,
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
        let placed = call_method_cached(
            &ADD_ITEM,
            &mut ctx.env,
            &inv,
            "net/minecraft/world/entity/player/Inventory",
            "placeItemBackInInventory",
            "(Lnet/minecraft/world/item/ItemStack;)V",
            &[JValue::Object(stack.as_jobject())],
        );
        if placed.is_err() {
            let _ = ctx.env.exception_clear();
            let sp = ServerPlayer(unsafe { JObject::from_raw(self.0.as_raw()) });
            let ok = sp.give_item(ctx, stack);
            std::mem::forget(sp);
            ok?;
        }
        Ok(())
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
