//! SpongePowered Mixin callback helpers (`CallbackInfo`, `CallbackInfoReturnable`).

use std::sync::OnceLock;

use jni::objects::{JObject, JValue};

use crate::error::FabricError;
use crate::jni_cache::{call_method_cached, CachedMethodId};
use crate::runtime::JvmContext;

/// Wrapper for SpongePowered Mixin `CallbackInfo` / `CallbackInfoReturnable`.
#[repr(transparent)]
#[derive(Debug)]
pub struct CallbackInfo<'local> {
    obj: JObject<'local>,
}

impl<'local> CallbackInfo<'local> {
    pub fn from_raw(obj: JObject<'local>) -> Self {
        Self { obj }
    }

    pub fn as_raw(&self) -> &JObject<'local> {
        &self.obj
    }

    pub fn cancel(&self, ctx: &mut JvmContext<'local>) -> Result<(), FabricError> {
        static CANCEL_ID: OnceLock<CachedMethodId> = OnceLock::new();
        call_method_cached(
            &CANCEL_ID,
            &mut ctx.env,
            &self.obj,
            "org/spongepowered/asm/mixin/injection/callback/CallbackInfo",
            "cancel",
            "()V",
            &[],
        )?;
        Ok(())
    }

    pub fn is_cancelled(&self, ctx: &mut JvmContext<'local>) -> Result<bool, FabricError> {
        static IS_CANCELLED_ID: OnceLock<CachedMethodId> = OnceLock::new();
        let val = call_method_cached(
            &IS_CANCELLED_ID,
            &mut ctx.env,
            &self.obj,
            "org/spongepowered/asm/mixin/injection/callback/CallbackInfo",
            "isCancelled",
            "()Z",
            &[],
        )?;
        Ok(val.z()?)
    }
}

/// Wrapper for `CallbackInfoReturnable<T>`.
#[repr(transparent)]
#[derive(Debug)]
pub struct CallbackInfoReturnable<'local> {
    obj: JObject<'local>,
}

impl<'local> CallbackInfoReturnable<'local> {
    pub fn from_raw(obj: JObject<'local>) -> Self {
        Self { obj }
    }

    pub fn cancel(&self, ctx: &mut JvmContext<'local>) -> Result<(), FabricError> {
        CallbackInfo {
            obj: unsafe { JObject::from_raw(self.obj.as_raw()) },
        }
        .cancel(ctx)
    }

    pub fn set_return_value(
        &self,
        ctx: &mut JvmContext<'local>,
        value: &JObject<'local>,
    ) -> Result<(), FabricError> {
        static SET_RET_ID: OnceLock<CachedMethodId> = OnceLock::new();
        call_method_cached(
            &SET_RET_ID,
            &mut ctx.env,
            &self.obj,
            "org/spongepowered/asm/mixin/injection/callback/CallbackInfoReturnable",
            "setReturnValue",
            "(Ljava/lang/Object;)V",
            &[JValue::Object(value)],
        )?;
        Ok(())
    }

    pub fn get_return_value(
        &self,
        ctx: &mut JvmContext<'local>,
    ) -> Result<JObject<'local>, FabricError> {
        static GET_RET_ID: OnceLock<CachedMethodId> = OnceLock::new();
        let val = call_method_cached(
            &GET_RET_ID,
            &mut ctx.env,
            &self.obj,
            "org/spongepowered/asm/mixin/injection/callback/CallbackInfoReturnable",
            "getReturnValue",
            "()Ljava/lang/Object;",
            &[],
        )?;
        Ok(val.l()?)
    }
}
