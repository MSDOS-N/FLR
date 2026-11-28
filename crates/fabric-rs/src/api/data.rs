//! Fabric data attachments (`AttachmentRegistry`), permissions (`Permissions::check`),
//! and storage/resource extension points.

use std::sync::OnceLock;

use jni::objects::{JObject, JValue};

use crate::api::base::{identifier_java_class, Identifier};
use crate::error::FabricError;
use crate::jni_cache::{call_static_method_cached, CachedStaticMethodId};
use crate::runtime::JvmContext;

#[repr(transparent)]
#[derive(Debug)]
pub struct AttachmentType<'local>(pub JObject<'local>);

pub struct AttachmentRegistry;

impl AttachmentRegistry {
    pub fn create<'local>(
        ctx: &mut JvmContext<'local>,
        id: &Identifier,
    ) -> Result<AttachmentType<'local>, FabricError> {
        let ident_cls = identifier_java_class(ctx);
        let id_obj = id.to_java(ctx)?;
        static CREATE_ID: OnceLock<CachedStaticMethodId> = OnceLock::new();
        let val = call_static_method_cached(
            &CREATE_ID,
            &mut ctx.env,
            "net/fabricmc/fabric/api/attachment/v1/AttachmentRegistry",
            "create",
            &format!("(L{ident_cls};)Lnet/fabricmc/fabric/api/attachment/v1/AttachmentType;"),
            &[JValue::Object(&id_obj)],
        )?;
        Ok(AttachmentType(val.l()?))
    }
}

pub struct ItemStorage;
pub struct FluidStorage;
pub struct Permissions;
pub struct LootTableEvents;
pub struct ResourceLoader;

impl Permissions {
    pub fn check(
        ctx: &mut JvmContext<'_>,
        source: &JObject<'_>,
        perm: &str,
        fallback_level: i32,
    ) -> Result<bool, FabricError> {
        static CHECK_ID: OnceLock<CachedStaticMethodId> = OnceLock::new();
        let perm_j = ctx.new_string(perm)?;
        match call_static_method_cached(
            &CHECK_ID,
            &mut ctx.env,
            "me/lucko/fabric/api/permissions/v0/Permissions",
            "check",
            "(Lnet/minecraft/commands/SharedSuggestionProvider;Ljava/lang/String;I)Z",
            &[
                JValue::Object(source),
                JValue::Object(&perm_j.into()),
                JValue::Int(fallback_level),
            ],
        ) {
            Ok(v) => Ok(v.z()?),
            Err(_) => {
                let _ = ctx.env.exception_clear();
                Ok(false)
            }
        }
    }
}
