//! Fabric lifecycle, server/client tick, entity, chunk, block-entity, and combat event hooks.

use jni::objects::{JObject, JValue};
use jni::JNIEnv;

use crate::api::entity::{Entity, Player};
use crate::api::registry::BlockEntity;
use crate::api::server::MinecraftServer;
use crate::api::world::{BlockPos, BlockState, Direction, InteractionHand, InteractionResult, Level, ServerLevel};
use crate::error::FabricError;
use crate::events::{obj_closure, register_static_fabric_event, void_closure};
use crate::runtime::{EnvType, JvmContext, McObject};

fn reg_void_event(
    ctx: &mut JvmContext<'_>,
    holder: &str,
    field: &str,
    iface: &str,
    f: impl for<'a> FnMut(&mut JvmContext<'a>, &[JObject<'a>]) -> Result<(), FabricError> + Send + 'static,
) -> Result<(), FabricError> {
    let mut cb = f;
    let closure = void_closure(move |env: &mut JNIEnv, args: &[JObject]| {
        let mut inner = JvmContext::from_env(unsafe { JNIEnv::from_raw(env.get_raw()) }?);
        cb(&mut inner, args)
    });
    register_static_fabric_event(&mut ctx.env, holder, field, iface, closure)
}

fn reg_ret_event(
    ctx: &mut JvmContext<'_>,
    holder: &str,
    field: &str,
    iface: &str,
    f: impl for<'a> FnMut(&mut JvmContext<'a>, &[JObject<'a>]) -> Result<JObject<'a>, FabricError>
        + Send
        + 'static,
) -> Result<(), FabricError> {
    let mut cb = f;
    let closure = obj_closure(move |env, args| {
        let mut inner = JvmContext::from_env(unsafe { JNIEnv::from_raw(env.get_raw()) }?);
        let borrowed: Vec<JObject<'_>> = args
            .iter()
            .map(|o| unsafe { JObject::from_raw(o.as_raw()) })
            .collect();
        let res = cb(&mut inner, &borrowed);
        for o in borrowed {
            std::mem::forget(o);
        }
        res
    });
    register_static_fabric_event(&mut ctx.env, holder, field, iface, closure)
}

pub struct ServerLifecycleEvents;

impl ServerLifecycleEvents {
    const HOLDER: &'static str = "net/fabricmc/fabric/api/event/lifecycle/v1/ServerLifecycleEvents";

    pub fn on_server_starting<F>(ctx: &mut JvmContext<'_>, mut f: F) -> Result<(), FabricError>
    where
        F: for<'a> FnMut(&mut JvmContext<'a>, &MinecraftServer<'a>) -> Result<(), FabricError> + Send + 'static,
    {
        reg_void_event(
            ctx,
            Self::HOLDER,
            "SERVER_STARTING",
            "net/fabricmc/fabric/api/event/lifecycle/v1/ServerLifecycleEvents$ServerStarting",
            move |c, args| {
                let srv = MinecraftServer::from_jobject(unsafe { JObject::from_raw(args[0].as_raw()) });
                let r = f(c, &srv);
                std::mem::forget(srv);
                r
            },
        )
    }

    pub fn on_server_started<F>(ctx: &mut JvmContext<'_>, mut f: F) -> Result<(), FabricError>
    where
        F: for<'a> FnMut(&mut JvmContext<'a>, &MinecraftServer<'a>) -> Result<(), FabricError> + Send + 'static,
    {
        reg_void_event(
            ctx,
            Self::HOLDER,
            "SERVER_STARTED",
            "net/fabricmc/fabric/api/event/lifecycle/v1/ServerLifecycleEvents$ServerStarted",
            move |c, args| {
                let srv = MinecraftServer::from_jobject(unsafe { JObject::from_raw(args[0].as_raw()) });
                let r = f(c, &srv);
                std::mem::forget(srv);
                r
            },
        )
    }

    pub fn on_server_stopping<F>(ctx: &mut JvmContext<'_>, mut f: F) -> Result<(), FabricError>
    where
        F: for<'a> FnMut(&mut JvmContext<'a>, &MinecraftServer<'a>) -> Result<(), FabricError> + Send + 'static,
    {
        reg_void_event(
            ctx,
            Self::HOLDER,
            "SERVER_STOPPING",
            "net/fabricmc/fabric/api/event/lifecycle/v1/ServerLifecycleEvents$ServerStopping",
            move |c, args| {
                let srv = MinecraftServer::from_jobject(unsafe { JObject::from_raw(args[0].as_raw()) });
                let r = f(c, &srv);
                std::mem::forget(srv);
                r
            },
        )
    }

    pub fn on_server_stopped<F>(ctx: &mut JvmContext<'_>, mut f: F) -> Result<(), FabricError>
    where
        F: for<'a> FnMut(&mut JvmContext<'a>, &MinecraftServer<'a>) -> Result<(), FabricError> + Send + 'static,
    {
        reg_void_event(
            ctx,
            Self::HOLDER,
            "SERVER_STOPPED",
            "net/fabricmc/fabric/api/event/lifecycle/v1/ServerLifecycleEvents$ServerStopped",
            move |c, args| {
                let srv = MinecraftServer::from_jobject(unsafe { JObject::from_raw(args[0].as_raw()) });
                let r = f(c, &srv);
                std::mem::forget(srv);
                r
            },
        )
    }
}

pub struct ServerTickEvents;

impl ServerTickEvents {
    const HOLDER: &'static str = "net/fabricmc/fabric/api/event/lifecycle/v1/ServerTickEvents";

    pub fn on_start_tick<F>(ctx: &mut JvmContext<'_>, mut f: F) -> Result<(), FabricError>
    where
        F: for<'a> FnMut(&mut JvmContext<'a>, &MinecraftServer<'a>) -> Result<(), FabricError> + Send + 'static,
    {
        reg_void_event(
            ctx,
            Self::HOLDER,
            "START_SERVER_TICK",
            "net/fabricmc/fabric/api/event/lifecycle/v1/ServerTickEvents$StartTick",
            move |c, args| {
                let srv = MinecraftServer::from_jobject(unsafe { JObject::from_raw(args[0].as_raw()) });
                let r = f(c, &srv);
                std::mem::forget(srv);
                r
            },
        )
    }

    pub fn on_end_tick<F>(ctx: &mut JvmContext<'_>, mut f: F) -> Result<(), FabricError>
    where
        F: for<'a> FnMut(&mut JvmContext<'a>, &MinecraftServer<'a>) -> Result<(), FabricError> + Send + 'static,
    {
        reg_void_event(
            ctx,
            Self::HOLDER,
            "END_SERVER_TICK",
            "net/fabricmc/fabric/api/event/lifecycle/v1/ServerTickEvents$EndTick",
            move |c, args| {
                let srv = MinecraftServer::from_jobject(unsafe { JObject::from_raw(args[0].as_raw()) });
                let r = f(c, &srv);
                std::mem::forget(srv);
                r
            },
        )
    }

    pub fn on_end_level_tick<F>(ctx: &mut JvmContext<'_>, mut f: F) -> Result<(), FabricError>
    where
        F: for<'a> FnMut(&mut JvmContext<'a>, &ServerLevel<'a>) -> Result<(), FabricError> + Send + 'static,
    {
        let (field, iface) = if ctx.has_class("net/fabricmc/fabric/api/event/lifecycle/v1/ServerTickEvents$EndLevelTick") {
            ("END_LEVEL_TICK", "net/fabricmc/fabric/api/event/lifecycle/v1/ServerTickEvents$EndLevelTick")
        } else {
            ("END_WORLD_TICK", "net/fabricmc/fabric/api/event/lifecycle/v1/ServerTickEvents$EndWorldTick")
        };
        reg_void_event(ctx, Self::HOLDER, field, iface, move |c, args| {
            let lvl = ServerLevel::from_jobject(unsafe { JObject::from_raw(args[0].as_raw()) });
            let r = f(c, &lvl);
            std::mem::forget(lvl);
            r
        })
    }
}

pub struct CommonLifecycleEvents;

impl CommonLifecycleEvents {
    pub fn on_tags_loaded<F>(ctx: &mut JvmContext<'_>, mut f: F) -> Result<(), FabricError>
    where
        F: for<'a> FnMut(&mut JvmContext<'a>, &JObject<'a>, bool) -> Result<(), FabricError> + Send + 'static,
    {
        reg_void_event(
            ctx,
            "net/fabricmc/fabric/api/event/lifecycle/v1/CommonLifecycleEvents",
            "TAGS_LOADED",
            "net/fabricmc/fabric/api/event/lifecycle/v1/CommonLifecycleEvents$TagsLoaded",
            move |c, args| {
                let is_client = c
                    .env
                    .call_method(&args[1], "booleanValue", "()Z", &[])?
                    .z()?;
                f(c, &args[0], is_client)
            },
        )
    }
}

pub struct AttackBlockCallback;

impl AttackBlockCallback {
    pub fn register<F>(ctx: &mut JvmContext<'_>, mut f: F) -> Result<(), FabricError>
    where
        F: for<'a> FnMut(
                &mut JvmContext<'a>,
                &Player<'a>,
                &Level<'a>,
                InteractionHand,
                &BlockPos<'a>,
                &JObject<'a>,
            ) -> Result<InteractionResult, FabricError>
            + Send
            + 'static,
    {
        reg_ret_event(
            ctx,
            "net/fabricmc/fabric/api/event/player/AttackBlockCallback",
            "EVENT",
            "net/fabricmc/fabric/api/event/player/AttackBlockCallback",
            move |c, args| {
                let player = Player::from_jobject(unsafe { JObject::from_raw(args[0].as_raw()) });
                let level = Level::from_jobject(unsafe { JObject::from_raw(args[1].as_raw()) });
                let hand_name = c.call_to_string(&args[2])?;
                let hand = if hand_name == "OFF_HAND" {
                    InteractionHand::OffHand
                } else {
                    InteractionHand::MainHand
                };
                let pos = BlockPos::from_jobject(unsafe { JObject::from_raw(args[3].as_raw()) });
                let res = f(c, &player, &level, hand, &pos, &args[4]);
                std::mem::forget(player);
                std::mem::forget(level);
                std::mem::forget(pos);
                res?.to_java(c)
            },
        )
    }
}

pub struct AttackEntityCallback;

impl AttackEntityCallback {
    pub fn register<F>(ctx: &mut JvmContext<'_>, mut f: F) -> Result<(), FabricError>
    where
        F: for<'a> FnMut(
                &mut JvmContext<'a>,
                &Player<'a>,
                &Level<'a>,
                InteractionHand,
                &Entity<'a>,
            ) -> Result<InteractionResult, FabricError>
            + Send
            + 'static,
    {
        reg_ret_event(
            ctx,
            "net/fabricmc/fabric/api/event/player/AttackEntityCallback",
            "EVENT",
            "net/fabricmc/fabric/api/event/player/AttackEntityCallback",
            move |c, args| {
                let player = Player::from_jobject(unsafe { JObject::from_raw(args[0].as_raw()) });
                let level = Level::from_jobject(unsafe { JObject::from_raw(args[1].as_raw()) });
                let hand_name = c.call_to_string(&args[2])?;
                let hand = if hand_name == "OFF_HAND" {
                    InteractionHand::OffHand
                } else {
                    InteractionHand::MainHand
                };
                let entity = Entity::from_jobject(unsafe { JObject::from_raw(args[3].as_raw()) });
                let res = f(c, &player, &level, hand, &entity);
                std::mem::forget(player);
                std::mem::forget(level);
                std::mem::forget(entity);
                res?.to_java(c)
            },
        )
    }
}

pub struct PlayerBlockBreakEvents;

impl PlayerBlockBreakEvents {
    const HOLDER: &'static str = "net/fabricmc/fabric/api/event/player/PlayerBlockBreakEvents";

    pub fn on_before_break<F>(ctx: &mut JvmContext<'_>, mut f: F) -> Result<(), FabricError>
    where
        F: for<'a> FnMut(
                &mut JvmContext<'a>,
                &Level<'a>,
                &Player<'a>,
                &BlockPos<'a>,
                &BlockState<'a>,
            ) -> Result<bool, FabricError>
            + Send
            + 'static,
    {
        reg_ret_event(
            ctx,
            Self::HOLDER,
            "BEFORE",
            "net/fabricmc/fabric/api/event/player/PlayerBlockBreakEvents$Before",
            move |c, args| {
                let level = Level::from_jobject(unsafe { JObject::from_raw(args[0].as_raw()) });
                let player = Player::from_jobject(unsafe { JObject::from_raw(args[1].as_raw()) });
                let pos = BlockPos::from_jobject(unsafe { JObject::from_raw(args[2].as_raw()) });
                let state = BlockState::from_jobject(unsafe { JObject::from_raw(args[3].as_raw()) });
                let allow = f(c, &level, &player, &pos, &state);
                std::mem::forget(level);
                std::mem::forget(player);
                std::mem::forget(pos);
                std::mem::forget(state);
                let bool_cls = c.env.find_class("java/lang/Boolean")?;
                let boxed = c
                    .env
                    .call_static_method(
                        bool_cls,
                        "valueOf",
                        "(Z)Ljava/lang/Boolean;",
                        &[JValue::Bool(u8::from(allow?))],
                    )?
                    .l()?;
                Ok(boxed)
            },
        )
    }
}

pub struct ServerEntityEvents;

impl ServerEntityEvents {
    const HOLDER: &'static str = "net/fabricmc/fabric/api/event/lifecycle/v1/ServerEntityEvents";

    pub fn on_load<F>(ctx: &mut JvmContext<'_>, mut f: F) -> Result<(), FabricError>
    where
        F: for<'a> FnMut(&mut JvmContext<'a>, &Entity<'a>, &ServerLevel<'a>) -> Result<(), FabricError> + Send + 'static,
    {
        reg_void_event(
            ctx,
            Self::HOLDER,
            "ENTITY_LOAD",
            "net/fabricmc/fabric/api/event/lifecycle/v1/ServerEntityEvents$Load",
            move |c, args| {
                let ent = Entity::from_jobject(unsafe { JObject::from_raw(args[0].as_raw()) });
                let lvl = ServerLevel::from_jobject(unsafe { JObject::from_raw(args[1].as_raw()) });
                let r = f(c, &ent, &lvl);
                std::mem::forget(ent);
                std::mem::forget(lvl);
                r
            },
        )
    }
}

pub struct ServerChunkEvents;

impl ServerChunkEvents {
    const HOLDER: &'static str = "net/fabricmc/fabric/api/event/lifecycle/v1/ServerChunkEvents";

    pub fn on_chunk_load<F>(ctx: &mut JvmContext<'_>, mut f: F) -> Result<(), FabricError>
    where
        F: for<'a> FnMut(&mut JvmContext<'a>, &ServerLevel<'a>, &JObject<'a>) -> Result<(), FabricError> + Send + 'static,
    {
        reg_void_event(
            ctx,
            Self::HOLDER,
            "CHUNK_LOAD",
            "net/fabricmc/fabric/api/event/lifecycle/v1/ServerChunkEvents$Load",
            move |c, args| {
                let lvl = ServerLevel::from_jobject(unsafe { JObject::from_raw(args[0].as_raw()) });
                let r = f(c, &lvl, &args[1]);
                std::mem::forget(lvl);
                r
            },
        )
    }
}

pub struct ServerBlockEntityEvents;

impl ServerBlockEntityEvents {
    const HOLDER: &'static str = "net/fabricmc/fabric/api/event/lifecycle/v1/ServerBlockEntityEvents";

    pub fn on_load<F>(ctx: &mut JvmContext<'_>, mut f: F) -> Result<(), FabricError>
    where
        F: for<'a> FnMut(&mut JvmContext<'a>, &BlockEntity<'a>, &ServerLevel<'a>) -> Result<(), FabricError>
            + Send
            + 'static,
    {
        reg_void_event(
            ctx,
            Self::HOLDER,
            "BLOCK_ENTITY_LOAD",
            "net/fabricmc/fabric/api/event/lifecycle/v1/ServerBlockEntityEvents$Load",
            move |c, args| {
                let be = BlockEntity::from_jobject(unsafe { JObject::from_raw(args[0].as_raw()) });
                let lvl = ServerLevel::from_jobject(unsafe { JObject::from_raw(args[1].as_raw()) });
                let r = f(c, &be, &lvl);
                std::mem::forget(be);
                std::mem::forget(lvl);
                r
            },
        )
    }
}

pub struct ClientLifecycleEvents;

impl ClientLifecycleEvents {
    const HOLDER: &'static str =
        "net/fabricmc/fabric/api/client/event/lifecycle/v1/ClientLifecycleEvents";

    pub fn on_client_started<F>(ctx: &mut JvmContext<'_>, mut f: F) -> Result<(), FabricError>
    where
        F: for<'a> FnMut(&mut JvmContext<'a>, &JObject<'a>) -> Result<(), FabricError> + Send + 'static,
    {
        if ctx.env_type() != EnvType::Client {
            return Ok(());
        }
        reg_void_event(
            ctx,
            Self::HOLDER,
            "CLIENT_STARTED",
            "net/fabricmc/fabric/api/client/event/lifecycle/v1/ClientLifecycleEvents$ClientStarted",
            move |c, args| f(c, &args[0]),
        )
    }
}

pub struct ClientTickEvents;

impl ClientTickEvents {
    const HOLDER: &'static str =
        "net/fabricmc/fabric/api/client/event/lifecycle/v1/ClientTickEvents";

    pub fn on_end_tick<F>(ctx: &mut JvmContext<'_>, mut f: F) -> Result<(), FabricError>
    where
        F: for<'a> FnMut(&mut JvmContext<'a>, &JObject<'a>) -> Result<(), FabricError> + Send + 'static,
    {
        if ctx.env_type() != EnvType::Client {
            return Ok(());
        }
        reg_void_event(
            ctx,
            Self::HOLDER,
            "END_CLIENT_TICK",
            "net/fabricmc/fabric/api/client/event/lifecycle/v1/ClientTickEvents$EndTick",
            move |c, args| f(c, &args[0]),
        )
    }
}

#[allow(dead_code)]
fn _unused_direction(_: Direction) {}
