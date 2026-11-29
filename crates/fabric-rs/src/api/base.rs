//! Core identifiers, text components, resource keys, tags, and JVM boxing helpers.

use std::fmt;
use std::sync::OnceLock;

use jni::objects::{JObject, JValue};

use crate::error::FabricError;
use crate::jni_cache::{
    call_method_cached, call_static_method_cached, CachedMethodId, CachedStaticMethodId,
};
use crate::runtime::{JvmContext, McObject};

pub const DEFAULT_NAMESPACE: &str = "minecraft";

/// Detects the active resource identifier internal class (`net/minecraft/resources/Identifier` on 26.x+
/// or `net/minecraft/resources/ResourceLocation` on <= 1.21.x).
pub fn identifier_java_class(ctx: &mut JvmContext<'_>) -> &'static str {
    static IDENT_CLASS: OnceLock<&'static str> = OnceLock::new();
    *IDENT_CLASS.get_or_init(|| {
        if ctx.has_class("net/minecraft/resources/Identifier") {
            "net/minecraft/resources/Identifier"
        } else {
            "net/minecraft/resources/ResourceLocation"
        }
    })
}

/// Version-agnostic Minecraft resource identifier (`namespace:path`).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Identifier {
    pub namespace: String,
    pub path: String,
}

impl Identifier {
    pub fn new(namespace: impl Into<String>, path: impl Into<String>) -> Self {
        Self {
            namespace: namespace.into(),
            path: path.into(),
        }
    }

    pub fn vanilla(path: impl Into<String>) -> Self {
        Self::new(DEFAULT_NAMESPACE, path)
    }

    pub fn parse(raw: &str) -> Self {
        if let Some((ns, p)) = raw.split_once(':') {
            Self::new(ns, p)
        } else {
            Self::vanilla(raw)
        }
    }

    /// Converts this `Identifier` into a Java `net.minecraft.resources.Identifier` (or `ResourceLocation`).
    pub fn to_java<'local>(
        &self,
        ctx: &mut JvmContext<'local>,
    ) -> Result<JObject<'local>, FabricError> {
        let cls_name = identifier_java_class(ctx);
        let ns_j = ctx.new_string(&self.namespace)?;
        let path_j = ctx.new_string(&self.path)?;

        // Try `fromNamespaceAndPath(String, String)` on 1.21+/26.3, otherwise `tryBuild` (1.20.x).
        static HAS_FROM_NS_PATH: OnceLock<bool> = OnceLock::new();
        static FROM_NS_PATH: OnceLock<CachedStaticMethodId> = OnceLock::new();
        static TRY_BUILD: OnceLock<CachedStaticMethodId> = OnceLock::new();
        let ret_desc = format!("(Ljava/lang/String;Ljava/lang/String;)L{cls_name};");
        let use_from_ns = crate::jni_cache::has_static_method_cached(
            &HAS_FROM_NS_PATH,
            &mut ctx.env,
            cls_name,
            "fromNamespaceAndPath",
            &ret_desc,
        );
        if use_from_ns {
            let v = call_static_method_cached(
                &FROM_NS_PATH,
                &mut ctx.env,
                cls_name,
                "fromNamespaceAndPath",
                &ret_desc,
                &[JValue::Object(&ns_j.into()), JValue::Object(&path_j.into())],
            )?;
            Ok(v.l()?)
        } else {
            let v = call_static_method_cached(
                &TRY_BUILD,
                &mut ctx.env,
                cls_name,
                "tryBuild",
                &ret_desc,
                &[JValue::Object(&ns_j.into()), JValue::Object(&path_j.into())],
            )?;
            Ok(v.l()?)
        }
    }

    pub fn from_java<'local>(
        ctx: &mut JvmContext<'local>,
        obj: &JObject<'local>,
    ) -> Result<Self, FabricError> {
        let s = ctx.call_to_string(obj)?;
        Ok(Self::parse(&s))
    }
}

impl fmt::Display for Identifier {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.namespace, self.path)
    }
}

/// Wrapper for `net.minecraft.resources.ResourceKey<T>`.
#[repr(transparent)]
#[derive(Debug)]
pub struct ResourceKey<'local>(JObject<'local>);

impl<'local> ResourceKey<'local> {
    pub fn create(
        ctx: &mut JvmContext<'local>,
        registry_key: &ResourceKey<'local>,
        id: &Identifier,
    ) -> Result<Self, FabricError> {
        let ident_cls = identifier_java_class(ctx);
        let id_obj = id.to_java(ctx)?;
        let desc = format!(
            "(Lnet/minecraft/resources/ResourceKey;L{ident_cls};)Lnet/minecraft/resources/ResourceKey;"
        );
        static CREATE_ID: OnceLock<CachedStaticMethodId> = OnceLock::new();
        let val = call_static_method_cached(
            &CREATE_ID,
            &mut ctx.env,
            "net/minecraft/resources/ResourceKey",
            "create",
            &desc,
            &[
                JValue::Object(registry_key.as_jobject()),
                JValue::Object(&id_obj),
            ],
        )?;
        Ok(Self(val.l()?))
    }

    pub fn create_registry_key(
        ctx: &mut JvmContext<'local>,
        id: &Identifier,
    ) -> Result<Self, FabricError> {
        let ident_cls = identifier_java_class(ctx);
        let id_obj = id.to_java(ctx)?;
        let desc = format!("(L{ident_cls};)Lnet/minecraft/resources/ResourceKey;");
        static CREATE_REG_ID: OnceLock<CachedStaticMethodId> = OnceLock::new();
        let val = call_static_method_cached(
            &CREATE_REG_ID,
            &mut ctx.env,
            "net/minecraft/resources/ResourceKey",
            "createRegistryKey",
            &desc,
            &[JValue::Object(&id_obj)],
        )?;
        Ok(Self(val.l()?))
    }
}

impl<'local> AsRef<JObject<'local>> for ResourceKey<'local> {
    fn as_ref(&self) -> &JObject<'local> {
        &self.0
    }
}

impl<'local> McObject<'local> for ResourceKey<'local> {
    const JAVA_CLASS: &'static str = "net/minecraft/resources/ResourceKey";
    fn from_jobject(obj: JObject<'local>) -> Self {
        Self(obj)
    }
}

/// Wrapper for `net.minecraft.network.chat.Component` (`Text` in Yarn).
#[repr(transparent)]
#[derive(Debug)]
pub struct Component<'local>(JObject<'local>);

impl<'local> Component<'local> {
    pub fn literal(ctx: &mut JvmContext<'local>, text: &str) -> Result<Self, FabricError> {
        static LITERAL_ID: OnceLock<CachedStaticMethodId> = OnceLock::new();
        let jstr = ctx.new_string(text)?;
        let val = call_static_method_cached(
            &LITERAL_ID,
            &mut ctx.env,
            "net/minecraft/network/chat/Component",
            "literal",
            "(Ljava/lang/String;)Lnet/minecraft/network/chat/MutableComponent;",
            &[JValue::Object(&jstr.into())],
        )?;
        Ok(Self(val.l()?))
    }

    pub fn translatable(ctx: &mut JvmContext<'local>, key: &str) -> Result<Self, FabricError> {
        static TRANS_ID: OnceLock<CachedStaticMethodId> = OnceLock::new();
        let jstr = ctx.new_string(key)?;
        let val = call_static_method_cached(
            &TRANS_ID,
            &mut ctx.env,
            "net/minecraft/network/chat/Component",
            "translatable",
            "(Ljava/lang/String;)Lnet/minecraft/network/chat/MutableComponent;",
            &[JValue::Object(&jstr.into())],
        )?;
        Ok(Self(val.l()?))
    }

    pub fn get_string(&self, ctx: &mut JvmContext<'local>) -> Result<String, FabricError> {
        static GET_STR_ID: OnceLock<CachedMethodId> = OnceLock::new();
        let val = call_method_cached(
            &GET_STR_ID,
            &mut ctx.env,
            &self.0,
            "net/minecraft/network/chat/Component",
            "getString",
            "()Ljava/lang/String;",
            &[],
        )?;
        let obj = val.l()?;
        ctx.get_string(&obj)
    }
}

impl<'local> AsRef<JObject<'local>> for Component<'local> {
    fn as_ref(&self) -> &JObject<'local> {
        &self.0
    }
}

impl<'local> McObject<'local> for Component<'local> {
    const JAVA_CLASS: &'static str = "net/minecraft/network/chat/Component";
    fn from_jobject(obj: JObject<'local>) -> Self {
        Self(obj)
    }
}

/// Wrapper for `net.minecraft.tags.TagKey<T>`.
#[repr(transparent)]
#[derive(Debug)]
pub struct TagKey<'local>(JObject<'local>);

impl<'local> TagKey<'local> {
    pub fn create(
        ctx: &mut JvmContext<'local>,
        registry_key: &ResourceKey<'local>,
        id: &Identifier,
    ) -> Result<Self, FabricError> {
        let ident_cls = identifier_java_class(ctx);
        let id_obj = id.to_java(ctx)?;
        let desc = format!(
            "(Lnet/minecraft/resources/ResourceKey;L{ident_cls};)Lnet/minecraft/tags/TagKey;"
        );
        static CREATE_TAG: OnceLock<CachedStaticMethodId> = OnceLock::new();
        let val = call_static_method_cached(
            &CREATE_TAG,
            &mut ctx.env,
            "net/minecraft/tags/TagKey",
            "create",
            &desc,
            &[
                JValue::Object(registry_key.as_jobject()),
                JValue::Object(&id_obj),
            ],
        )?;
        Ok(Self(val.l()?))
    }
}

impl<'local> AsRef<JObject<'local>> for TagKey<'local> {
    fn as_ref(&self) -> &JObject<'local> {
        &self.0
    }
}

impl<'local> McObject<'local> for TagKey<'local> {
    const JAVA_CLASS: &'static str = "net/minecraft/tags/TagKey";
    fn from_jobject(obj: JObject<'local>) -> Self {
        Self(obj)
    }
}

pub fn box_bool<'local>(
    ctx: &mut JvmContext<'local>,
    value: bool,
) -> Result<JObject<'local>, FabricError> {
    static VAL_OF: OnceLock<CachedStaticMethodId> = OnceLock::new();
    Ok(call_static_method_cached(
        &VAL_OF,
        &mut ctx.env,
        "java/lang/Boolean",
        "valueOf",
        "(Z)Ljava/lang/Boolean;",
        &[JValue::Bool(u8::from(value))],
    )?
    .l()?)
}

pub fn box_int<'local>(
    ctx: &mut JvmContext<'local>,
    value: i32,
) -> Result<JObject<'local>, FabricError> {
    static VAL_OF: OnceLock<CachedStaticMethodId> = OnceLock::new();
    Ok(call_static_method_cached(
        &VAL_OF,
        &mut ctx.env,
        "java/lang/Integer",
        "valueOf",
        "(I)Ljava/lang/Integer;",
        &[JValue::Int(value)],
    )?
    .l()?)
}

pub fn box_float<'local>(
    ctx: &mut JvmContext<'local>,
    value: f32,
) -> Result<JObject<'local>, FabricError> {
    static VAL_OF: OnceLock<CachedStaticMethodId> = OnceLock::new();
    Ok(call_static_method_cached(
        &VAL_OF,
        &mut ctx.env,
        "java/lang/Float",
        "valueOf",
        "(F)Ljava/lang/Float;",
        &[JValue::Float(value)],
    )?
    .l()?)
}

pub fn box_long<'local>(
    ctx: &mut JvmContext<'local>,
    value: i64,
) -> Result<JObject<'local>, FabricError> {
    static VAL_OF: OnceLock<CachedStaticMethodId> = OnceLock::new();
    Ok(call_static_method_cached(
        &VAL_OF,
        &mut ctx.env,
        "java/lang/Long",
        "valueOf",
        "(J)Ljava/lang/Long;",
        &[JValue::Long(value)],
    )?
    .l()?)
}

pub fn unbox_bool<'a>(ctx: &mut JvmContext<'a>, obj: &JObject<'a>) -> Result<bool, FabricError> {
    static BOOL_VAL: OnceLock<CachedMethodId> = OnceLock::new();
    Ok(call_method_cached(
        &BOOL_VAL,
        &mut ctx.env,
        obj,
        "java/lang/Boolean",
        "booleanValue",
        "()Z",
        &[],
    )?
    .z()?)
}

pub fn unbox_int<'a>(ctx: &mut JvmContext<'a>, obj: &JObject<'a>) -> Result<i32, FabricError> {
    static INT_VAL: OnceLock<CachedMethodId> = OnceLock::new();
    Ok(call_method_cached(
        &INT_VAL,
        &mut ctx.env,
        obj,
        "java/lang/Number",
        "intValue",
        "()I",
        &[],
    )?
    .i()?)
}

pub fn unbox_float<'a>(ctx: &mut JvmContext<'a>, obj: &JObject<'a>) -> Result<f32, FabricError> {
    static FLOAT_VAL: OnceLock<CachedMethodId> = OnceLock::new();
    Ok(call_method_cached(
        &FLOAT_VAL,
        &mut ctx.env,
        obj,
        "java/lang/Number",
        "floatValue",
        "()F",
        &[],
    )?
    .f()?)
}

pub fn unbox_double<'a>(ctx: &mut JvmContext<'a>, obj: &JObject<'a>) -> Result<f64, FabricError> {
    static DOUBLE_VAL: OnceLock<CachedMethodId> = OnceLock::new();
    Ok(call_method_cached(
        &DOUBLE_VAL,
        &mut ctx.env,
        obj,
        "java/lang/Number",
        "doubleValue",
        "()D",
        &[],
    )?
    .d()?)
}
