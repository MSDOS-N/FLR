//! `MinecraftServer` wrapper for world access, version inspection, and tick counts.

use std::sync::OnceLock;

use jni::objects::JObject;

use crate::api::world::ServerLevel;
use crate::error::FabricError;
use crate::jni_cache::{call_method_cached, CachedMethodId};
use crate::runtime::{JvmContext, McObject};

/// Wrapper for `net.minecraft.server.MinecraftServer`.
#[repr(transparent)]
#[derive(Debug)]
pub struct MinecraftServer<'local>(JObject<'local>);

impl<'local> MinecraftServer<'local> {
    pub fn overworld(&self, ctx: &mut JvmContext<'local>) -> Result<ServerLevel<'local>, FabricError> {
        static OVERWORLD_ID: OnceLock<CachedMethodId> = OnceLock::new();
        let val = call_method_cached(
            &OVERWORLD_ID,
            &mut ctx.env,
            &self.0,
            "net/minecraft/server/MinecraftServer",
            "overworld",
            "()Lnet/minecraft/server/level/ServerLevel;",
            &[],
        )?;
        Ok(ServerLevel(val.l()?))
    }

    pub fn get_server_version(&self, ctx: &mut JvmContext<'local>) -> Result<String, FabricError> {
        static VER_ID: OnceLock<CachedMethodId> = OnceLock::new();
        let val = call_method_cached(
            &VER_ID,
            &mut ctx.env,
            &self.0,
            "net/minecraft/server/MinecraftServer",
            "getServerVersion",
            "()Ljava/lang/String;",
            &[],
        )?;
        let obj = val.l()?;
        ctx.get_string(&obj)
    }

    pub fn get_tick_count(&self, ctx: &mut JvmContext<'local>) -> Result<i32, FabricError> {
        static TICK_ID: OnceLock<CachedMethodId> = OnceLock::new();
        Ok(call_method_cached(
            &TICK_ID,
            &mut ctx.env,
            &self.0,
            "net/minecraft/server/MinecraftServer",
            "getTickCount",
            "()I",
            &[],
        )?
        .i()?)
    }
}

impl<'local> AsRef<JObject<'local>> for MinecraftServer<'local> {
    fn as_ref(&self) -> &JObject<'local> {
        &self.0
    }
}

impl<'local> McObject<'local> for MinecraftServer<'local> {
    const JAVA_CLASS: &'static str = "net/minecraft/server/MinecraftServer";
    fn from_jobject(obj: JObject<'local>) -> Self {
        Self(obj)
    }
}
