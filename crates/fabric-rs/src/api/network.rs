//! Fabric Networking API (`PayloadTypeRegistry`, `FriendlyByteBuf`, C2S/S2C, and connection events).

use std::sync::OnceLock;

use jni::objects::{JObject, JValue};
use jni::JNIEnv;

use crate::api::base::Identifier;
use crate::api::entity::ServerPlayer;
use crate::api::server::MinecraftServer;
use crate::error::FabricError;
use crate::events::{create_dynamic_proxy, register_static_fabric_event, void_closure};
use crate::jni_cache::{
    call_method_cached, call_static_method_cached, new_object_cached, CachedMethodId,
    CachedStaticMethodId,
};
use crate::runtime::{EnvType, JvmContext, McObject};

#[repr(transparent)]
#[derive(Debug)]
pub struct FriendlyByteBuf<'local>(pub JObject<'local>);

impl<'local> FriendlyByteBuf<'local> {
    pub fn write_utf(&self, ctx: &mut JvmContext<'local>, s: &str) -> Result<(), FabricError> {
        static WRITE_UTF: OnceLock<CachedMethodId> = OnceLock::new();
        let jstr = ctx.new_string(s)?;
        call_method_cached(
            &WRITE_UTF,
            &mut ctx.env,
            &self.0,
            "net/minecraft/network/FriendlyByteBuf",
            "writeUtf",
            "(Ljava/lang/String;)Lnet/minecraft/network/FriendlyByteBuf;",
            &[JValue::Object(&jstr.into())],
        )?;
        Ok(())
    }

    pub fn read_utf(&self, ctx: &mut JvmContext<'local>) -> Result<String, FabricError> {
        static READ_UTF: OnceLock<CachedMethodId> = OnceLock::new();
        let obj = call_method_cached(
            &READ_UTF,
            &mut ctx.env,
            &self.0,
            "net/minecraft/network/FriendlyByteBuf",
            "readUtf",
            "()Ljava/lang/String;",
            &[],
        )?
        .l()?;
        ctx.get_string(&obj)
    }
}

impl<'local> AsRef<JObject<'local>> for FriendlyByteBuf<'local> {
    fn as_ref(&self) -> &JObject<'local> {
        &self.0
    }
}

impl<'local> McObject<'local> for FriendlyByteBuf<'local> {
    const JAVA_CLASS: &'static str = "net/minecraft/network/FriendlyByteBuf";
    fn from_jobject(obj: JObject<'local>) -> Self {
        Self(obj)
    }
}

#[repr(transparent)]
#[derive(Debug)]
pub struct PacketSender<'local>(pub JObject<'local>);

impl<'local> PacketSender<'local> {
    pub fn send_payload(
        &self,
        ctx: &mut JvmContext<'local>,
        payload: &JObject<'local>,
    ) -> Result<(), FabricError> {
        static SEND_ID: OnceLock<CachedMethodId> = OnceLock::new();
        call_method_cached(
            &SEND_ID,
            &mut ctx.env,
            &self.0,
            "net/fabricmc/fabric/api/networking/v1/PacketSender",
            "sendPacket",
            "(Lnet/minecraft/network/protocol/common/custom/CustomPacketPayload;)V",
            &[JValue::Object(payload)],
        )?;
        Ok(())
    }
}

impl<'local> AsRef<JObject<'local>> for PacketSender<'local> {
    fn as_ref(&self) -> &JObject<'local> {
        &self.0
    }
}

impl<'local> McObject<'local> for PacketSender<'local> {
    const JAVA_CLASS: &'static str = "net/fabricmc/fabric/api/networking/v1/PacketSender";
    fn from_jobject(obj: JObject<'local>) -> Self {
        Self(obj)
    }
}

pub struct PayloadTypeRegistry;

impl PayloadTypeRegistry {
    /// Creates `CustomPacketPayload$Type<T>` for an `Identifier`.
    pub fn create_payload_type<'local>(
        ctx: &mut JvmContext<'local>,
        id: &Identifier,
    ) -> Result<JObject<'local>, FabricError> {
        let ident_cls = crate::api::base::identifier_java_class(ctx);
        let id_obj = id.to_java(ctx)?;
        static TYPE_CTOR: OnceLock<CachedMethodId> = OnceLock::new();
        new_object_cached(
            &TYPE_CTOR,
            &mut ctx.env,
            "net/minecraft/network/protocol/common/custom/CustomPacketPayload$Type",
            &format!("(L{ident_cls};)V"),
            &[JValue::Object(&id_obj)],
        )
    }

    /// Returns the serverboundPlay() (26.3+) or playC2S() (1.20.5-1.21.11) `PayloadTypeRegistry`.
    pub fn serverbound_play<'local>(
        ctx: &mut JvmContext<'local>,
    ) -> Result<JObject<'local>, FabricError> {
        const CLS: &str = "net/fabricmc/fabric/api/networking/v1/PayloadTypeRegistry";
        static SB_ID: OnceLock<CachedStaticMethodId> = OnceLock::new();
        static C2S_ID: OnceLock<CachedStaticMethodId> = OnceLock::new();
        match call_static_method_cached(
            &SB_ID,
            &mut ctx.env,
            CLS,
            "serverboundPlay",
            &format!("()L{CLS};"),
            &[],
        ) {
            Ok(v) => Ok(v.l()?),
            Err(_) => {
                crate::mappings::debug_log_and_clear_exception(
                    &mut ctx.env,
                    "PayloadTypeRegistry::clientbound_play",
                );
                let v = call_static_method_cached(
                    &C2S_ID,
                    &mut ctx.env,
                    CLS,
                    "playC2S",
                    &format!("()L{CLS};"),
                    &[],
                )?;
                Ok(v.l()?)
            }
        }
    }

    /// Returns the clientboundPlay() (26.3+) or playS2C() (1.20.5-1.21.11) `PayloadTypeRegistry`.
    pub fn clientbound_play<'local>(
        ctx: &mut JvmContext<'local>,
    ) -> Result<JObject<'local>, FabricError> {
        const CLS: &str = "net/fabricmc/fabric/api/networking/v1/PayloadTypeRegistry";
        static CB_ID: OnceLock<CachedStaticMethodId> = OnceLock::new();
        static S2C_ID: OnceLock<CachedStaticMethodId> = OnceLock::new();
        match call_static_method_cached(
            &CB_ID,
            &mut ctx.env,
            CLS,
            "clientboundPlay",
            &format!("()L{CLS};"),
            &[],
        ) {
            Ok(v) => Ok(v.l()?),
            Err(_) => {
                crate::mappings::debug_log_and_clear_exception(
                    &mut ctx.env,
                    "PayloadTypeRegistry::clientbound_play",
                );
                let v = call_static_method_cached(
                    &S2C_ID,
                    &mut ctx.env,
                    CLS,
                    "playS2C",
                    &format!("()L{CLS};"),
                    &[],
                )?;
                Ok(v.l()?)
            }
        }
    }

    /// Registers a `CustomPacketPayload$Type` + `StreamCodec` on a `PayloadTypeRegistry` instance.
    pub fn register<'local>(
        ctx: &mut JvmContext<'local>,
        registry: &JObject<'local>,
        payload_type: &JObject<'local>,
        stream_codec: &JObject<'local>,
    ) -> Result<(), FabricError> {
        static REG_METHOD: OnceLock<CachedMethodId> = OnceLock::new();
        call_method_cached(
            &REG_METHOD,
            &mut ctx.env,
            registry,
            "net/fabricmc/fabric/api/networking/v1/PayloadTypeRegistry",
            "register",
            "(Lnet/minecraft/network/protocol/common/custom/CustomPacketPayload$Type;Lnet/minecraft/network/codec/StreamCodec;)Lnet/minecraft/network/protocol/common/custom/CustomPacketPayload$TypeAndCodec;",
            &[JValue::Object(payload_type), JValue::Object(stream_codec)],
        )?;
        Ok(())
    }
}

pub struct ServerPlayNetworking;

impl ServerPlayNetworking {
    pub fn register_global_receiver<F>(
        ctx: &mut JvmContext<'_>,
        payload_type: &JObject<'_>,
        mut handler: F,
    ) -> Result<bool, FabricError>
    where
        F: for<'a> FnMut(&mut JvmContext<'a>, &JObject<'a>, &JObject<'a>) -> Result<(), FabricError>
            + Send
            + 'static,
    {
        let closure = void_closure(move |env: &mut JNIEnv, args: &[JObject]| {
            let mut inner = JvmContext::from_env(unsafe { JNIEnv::from_raw(env.get_raw()) }?);
            handler(&mut inner, &args[0], &args[1])
        });
        let proxy = create_dynamic_proxy(
            &mut ctx.env,
            "net/fabricmc/fabric/api/networking/v1/ServerPlayNetworking$PlayPayloadHandler",
            closure,
        )?;
        static REG_GLOBAL: OnceLock<CachedStaticMethodId> = OnceLock::new();
        Ok(call_static_method_cached(
            &REG_GLOBAL,
            &mut ctx.env,
            "net/fabricmc/fabric/api/networking/v1/ServerPlayNetworking",
            "registerGlobalReceiver",
            "(Lnet/minecraft/network/protocol/common/custom/CustomPacketPayload$Type;Lnet/fabricmc/fabric/api/networking/v1/ServerPlayNetworking$PlayPayloadHandler;)Z",
            &[JValue::Object(payload_type), JValue::Object(&proxy)],
        )?
        .z()?)
    }

    pub fn send(
        ctx: &mut JvmContext<'_>,
        player: &ServerPlayer<'_>,
        payload: &JObject<'_>,
    ) -> Result<(), FabricError> {
        static SEND: OnceLock<CachedStaticMethodId> = OnceLock::new();
        call_static_method_cached(
            &SEND,
            &mut ctx.env,
            "net/fabricmc/fabric/api/networking/v1/ServerPlayNetworking",
            "send",
            "(Lnet/minecraft/server/level/ServerPlayer;Lnet/minecraft/network/protocol/common/custom/CustomPacketPayload;)V",
            &[JValue::Object(player.as_jobject()), JValue::Object(payload)],
        )?;
        Ok(())
    }
}

pub struct ClientPlayNetworking;

impl ClientPlayNetworking {
    pub fn send(ctx: &mut JvmContext<'_>, payload: &JObject<'_>) -> Result<(), FabricError> {
        if ctx.env_type() != EnvType::Client {
            return Ok(());
        }
        static SEND: OnceLock<CachedStaticMethodId> = OnceLock::new();
        call_static_method_cached(
            &SEND,
            &mut ctx.env,
            "net/fabricmc/fabric/api/client/networking/v1/ClientPlayNetworking",
            "send",
            "(Lnet/minecraft/network/protocol/common/custom/CustomPacketPayload;)V",
            &[JValue::Object(payload)],
        )?;
        Ok(())
    }
}

pub struct ServerPlayConnectionEvents;

impl ServerPlayConnectionEvents {
    const HOLDER: &'static str = "net/fabricmc/fabric/api/networking/v1/ServerPlayConnectionEvents";

    pub fn on_join<F>(ctx: &mut JvmContext<'_>, mut f: F) -> Result<(), FabricError>
    where
        F: for<'a> FnMut(
                &mut JvmContext<'a>,
                &ServerPlayer<'a>,
                &PacketSender<'a>,
                &MinecraftServer<'a>,
            ) -> Result<(), FabricError>
            + Send
            + 'static,
    {
        let closure = void_closure(move |env: &mut JNIEnv, args: &[JObject]| {
            let mut inner = JvmContext::from_env(unsafe { JNIEnv::from_raw(env.get_raw()) }?);
            let handler = &args[0];
            let sender = std::mem::ManuallyDrop::new(PacketSender(unsafe {
                JObject::from_raw(args[1].as_raw())
            }));
            let srv = inner.borrow::<MinecraftServer>(&args[2]);
            let player_obj = inner
                .env
                .call_method(
                    handler,
                    "getPlayer",
                    "()Lnet/minecraft/server/level/ServerPlayer;",
                    &[],
                )?
                .l()?;
            let player = ServerPlayer::from_jobject(player_obj);
            f(&mut inner, &player, &sender, &srv)
        });
        register_static_fabric_event(
            &mut ctx.env,
            Self::HOLDER,
            "JOIN",
            "net/fabricmc/fabric/api/networking/v1/ServerPlayConnectionEvents$Join",
            closure,
        )
    }
}

pub struct ClientPlayConnectionEvents;

impl ClientPlayConnectionEvents {
    pub fn on_join<F>(ctx: &mut JvmContext<'_>, mut f: F) -> Result<(), FabricError>
    where
        F: for<'a> FnMut(&mut JvmContext<'a>, &JObject<'a>, &PacketSender<'a>, &JObject<'a>) -> Result<(), FabricError>
            + Send
            + 'static,
    {
        if ctx.env_type() != EnvType::Client {
            return Ok(());
        }
        let closure = void_closure(move |env: &mut JNIEnv, args: &[JObject]| {
            let mut inner = JvmContext::from_env(unsafe { JNIEnv::from_raw(env.get_raw()) }?);
            let sender = std::mem::ManuallyDrop::new(PacketSender(unsafe {
                JObject::from_raw(args[1].as_raw())
            }));
            f(&mut inner, &args[0], &sender, &args[2])
        });
        register_static_fabric_event(
            &mut ctx.env,
            "net/fabricmc/fabric/api/client/networking/v1/ClientPlayConnectionEvents",
            "JOIN",
            "net/fabricmc/fabric/api/client/networking/v1/ClientPlayConnectionEvents$Join",
            closure,
        )
    }
}

pub struct PlayerLookup;

impl PlayerLookup {
    pub fn all<'local>(
        ctx: &mut JvmContext<'local>,
        server: &MinecraftServer<'local>,
    ) -> Result<JObject<'local>, FabricError> {
        static ALL_ID: OnceLock<CachedStaticMethodId> = OnceLock::new();
        Ok(call_static_method_cached(
            &ALL_ID,
            &mut ctx.env,
            "net/fabricmc/fabric/api/networking/v1/PlayerLookup",
            "all",
            "(Lnet/minecraft/server/MinecraftServer;)Ljava/util/Collection;",
            &[JValue::Object(server.as_jobject())],
        )?
        .l()?)
    }
}
