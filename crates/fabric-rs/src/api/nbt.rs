//! `CompoundTag` (`NbtCompound`) and `ListTag` wrappers with `1.21.5+` / legacy fallback.

use std::sync::OnceLock;

use jni::objects::{JObject, JValue};

use crate::error::FabricError;
use crate::jni_cache::{call_method_cached, new_object_cached, CachedMethodId};
use crate::runtime::{JvmContext, McObject};

/// Version-adaptive wrapper for `net.minecraft.nbt.CompoundTag` (`NbtCompound`).
#[repr(transparent)]
#[derive(Debug)]
pub struct CompoundTag<'local>(pub JObject<'local>);

impl<'local> CompoundTag<'local> {
    pub fn new(ctx: &mut JvmContext<'local>) -> Result<Self, FabricError> {
        static CTOR: OnceLock<CachedMethodId> = OnceLock::new();
        let obj = new_object_cached(
            &CTOR,
            &mut ctx.env,
            "net/minecraft/nbt/CompoundTag",
            "()V",
            &[],
        )?;
        Ok(Self(obj))
    }

    pub fn put_int(
        &self,
        ctx: &mut JvmContext<'local>,
        key: &str,
        value: i32,
    ) -> Result<(), FabricError> {
        static PUT_INT: OnceLock<CachedMethodId> = OnceLock::new();
        let k = ctx.new_string(key)?;
        call_method_cached(
            &PUT_INT,
            &mut ctx.env,
            &self.0,
            "net/minecraft/nbt/CompoundTag",
            "putInt",
            "(Ljava/lang/String;I)V",
            &[JValue::Object(&k.into()), JValue::Int(value)],
        )?;
        Ok(())
    }

    pub fn contains(&self, ctx: &mut JvmContext<'local>, key: &str) -> Result<bool, FabricError> {
        static CONTAINS_ID: OnceLock<CachedMethodId> = OnceLock::new();
        let k = ctx.new_string(key)?;
        Ok(call_method_cached(
            &CONTAINS_ID,
            &mut ctx.env,
            &self.0,
            "net/minecraft/nbt/CompoundTag",
            "contains",
            "(Ljava/lang/String;)Z",
            &[JValue::Object(&k.into())],
        )?
        .z()?)
    }

    pub fn get_int_or(
        &self,
        ctx: &mut JvmContext<'local>,
        key: &str,
        default_val: i32,
    ) -> Result<i32, FabricError> {
        // MC 1.21.5+ / 26.3+ provides `getIntOr(String, int)`, earlier versions use `contains` + `getInt`.
        static HAS_GET_INT_OR: OnceLock<bool> = OnceLock::new();
        static GET_INT_OR: OnceLock<CachedMethodId> = OnceLock::new();
        static GET_INT_LEGACY: OnceLock<CachedMethodId> = OnceLock::new();
        let use_modern = crate::jni_cache::has_method_cached(
            &HAS_GET_INT_OR,
            &mut ctx.env,
            "net/minecraft/nbt/CompoundTag",
            "getIntOr",
            "(Ljava/lang/String;I)I",
        );
        if use_modern {
            let k = ctx.new_string(key)?;
            let v = call_method_cached(
                &GET_INT_OR,
                &mut ctx.env,
                &self.0,
                "net/minecraft/nbt/CompoundTag",
                "getIntOr",
                "(Ljava/lang/String;I)I",
                &[JValue::Object(&k.into()), JValue::Int(default_val)],
            )?;
            Ok(v.i()?)
        } else if !self.contains(ctx, key)? {
            Ok(default_val)
        } else {
            let k = ctx.new_string(key)?;
            let v = call_method_cached(
                &GET_INT_LEGACY,
                &mut ctx.env,
                &self.0,
                "net/minecraft/nbt/CompoundTag",
                "getInt",
                "(Ljava/lang/String;)I",
                &[JValue::Object(&k.into())],
            )?;
            Ok(v.i()?)
        }
    }

    pub fn put_string(
        &self,
        ctx: &mut JvmContext<'local>,
        key: &str,
        value: &str,
    ) -> Result<(), FabricError> {
        static PUT_STR: OnceLock<CachedMethodId> = OnceLock::new();
        let k = ctx.new_string(key)?;
        let v = ctx.new_string(value)?;
        call_method_cached(
            &PUT_STR,
            &mut ctx.env,
            &self.0,
            "net/minecraft/nbt/CompoundTag",
            "putString",
            "(Ljava/lang/String;Ljava/lang/String;)V",
            &[JValue::Object(&k.into()), JValue::Object(&v.into())],
        )?;
        Ok(())
    }

    pub fn get_string_or(
        &self,
        ctx: &mut JvmContext<'local>,
        key: &str,
        default_val: &str,
    ) -> Result<String, FabricError> {
        static HAS_GET_STR_OR: OnceLock<bool> = OnceLock::new();
        static GET_STR_OR: OnceLock<CachedMethodId> = OnceLock::new();
        static GET_STR_LEGACY: OnceLock<CachedMethodId> = OnceLock::new();
        let use_modern = crate::jni_cache::has_method_cached(
            &HAS_GET_STR_OR,
            &mut ctx.env,
            "net/minecraft/nbt/CompoundTag",
            "getStringOr",
            "(Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;",
        );
        if use_modern {
            let k = ctx.new_string(key)?;
            let d = ctx.new_string(default_val)?;
            let v = call_method_cached(
                &GET_STR_OR,
                &mut ctx.env,
                &self.0,
                "net/minecraft/nbt/CompoundTag",
                "getStringOr",
                "(Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;",
                &[JValue::Object(&k.into()), JValue::Object(&d.into())],
            )?;
            let obj = v.l()?;
            ctx.get_string(&obj)
        } else if !self.contains(ctx, key)? {
            Ok(default_val.to_string())
        } else {
            let k = ctx.new_string(key)?;
            let v = call_method_cached(
                &GET_STR_LEGACY,
                &mut ctx.env,
                &self.0,
                "net/minecraft/nbt/CompoundTag",
                "getString",
                "(Ljava/lang/String;)Ljava/lang/String;",
                &[JValue::Object(&k.into())],
            )?;
            let obj = v.l()?;
            ctx.get_string(&obj)
        }
    }
}

impl<'local> AsRef<JObject<'local>> for CompoundTag<'local> {
    fn as_ref(&self) -> &JObject<'local> {
        &self.0
    }
}

impl<'local> McObject<'local> for CompoundTag<'local> {
    const JAVA_CLASS: &'static str = "net/minecraft/nbt/CompoundTag";
    fn from_jobject(obj: JObject<'local>) -> Self {
        Self(obj)
    }
}

#[repr(transparent)]
#[derive(Debug)]
pub struct ListTag<'local>(pub JObject<'local>);

impl<'local> ListTag<'local> {
    pub fn new(ctx: &mut JvmContext<'local>) -> Result<Self, FabricError> {
        static CTOR: OnceLock<CachedMethodId> = OnceLock::new();
        Ok(Self(new_object_cached(
            &CTOR,
            &mut ctx.env,
            "net/minecraft/nbt/ListTag",
            "()V",
            &[],
        )?))
    }
}

impl<'local> AsRef<JObject<'local>> for ListTag<'local> {
    fn as_ref(&self) -> &JObject<'local> {
        &self.0
    }
}

impl<'local> McObject<'local> for ListTag<'local> {
    const JAVA_CLASS: &'static str = "net/minecraft/nbt/ListTag";
    fn from_jobject(obj: JObject<'local>) -> Self {
        Self(obj)
    }
}
