//! Brigadier command builder DSL and `CommandRegistrationCallback`.

use std::sync::OnceLock;

use jni::objects::{JObject, JValue};
use jni::JNIEnv;

use crate::api::base::Component;
use crate::api::entity::ServerPlayer;
use crate::api::server::MinecraftServer;
use crate::api::world::{BlockPos, ServerLevel};
use crate::error::FabricError;
use crate::events::{create_dynamic_proxy, obj_closure, register_static_fabric_event, void_closure};
use crate::jni_cache::{
    call_method_cached, call_static_method_cached, CachedMethodId, CachedStaticMethodId,
};
use crate::runtime::{EnvType, JvmContext, McObject};

#[repr(transparent)]
#[derive(Debug)]
pub struct CommandSourceStack<'local>(JObject<'local>);

impl<'local> CommandSourceStack<'local> {
    pub fn send_success(
        &self,
        ctx: &mut JvmContext<'local>,
        msg: &str,
        broadcast_to_ops: bool,
    ) -> Result<(), FabricError> {
        let comp = Component::literal(ctx, msg)?;
        let global_comp = ctx.persist_raw(comp.as_jobject())?;
        let supplier_closure = obj_closure(move |env, _args| {
            let local = env.new_local_ref(global_comp.as_obj())?;
            Ok(local)
        });
        let supplier_proxy =
            create_dynamic_proxy(&mut ctx.env, "java/util/function/Supplier", supplier_closure)?;
        static SEND_SUCCESS: OnceLock<CachedMethodId> = OnceLock::new();
        call_method_cached(
            &SEND_SUCCESS,
            &mut ctx.env,
            &self.0,
            "net/minecraft/commands/CommandSourceStack",
            "sendSuccess",
            "(Ljava/util/function/Supplier;Z)V",
            &[
                JValue::Object(&supplier_proxy),
                JValue::Bool(u8::from(broadcast_to_ops)),
            ],
        )?;
        Ok(())
    }

    pub fn send_failure(
        &self,
        ctx: &mut JvmContext<'local>,
        msg: &str,
    ) -> Result<(), FabricError> {
        let comp = Component::literal(ctx, msg)?;
        static SEND_FAIL: OnceLock<CachedMethodId> = OnceLock::new();
        call_method_cached(
            &SEND_FAIL,
            &mut ctx.env,
            &self.0,
            "net/minecraft/commands/CommandSourceStack",
            "sendFailure",
            "(Lnet/minecraft/network/chat/Component;)V",
            &[JValue::Object(comp.as_jobject())],
        )?;
        Ok(())
    }

    pub fn get_server(
        &self,
        ctx: &mut JvmContext<'local>,
    ) -> Result<MinecraftServer<'local>, FabricError> {
        static GET_SRV: OnceLock<CachedMethodId> = OnceLock::new();
        let val = call_method_cached(
            &GET_SRV,
            &mut ctx.env,
            &self.0,
            "net/minecraft/commands/CommandSourceStack",
            "getServer",
            "()Lnet/minecraft/server/MinecraftServer;",
            &[],
        )?;
        Ok(MinecraftServer::from_jobject(val.l()?))
    }

    pub fn get_level(
        &self,
        ctx: &mut JvmContext<'local>,
    ) -> Result<ServerLevel<'local>, FabricError> {
        static GET_LVL: OnceLock<CachedMethodId> = OnceLock::new();
        let val = call_method_cached(
            &GET_LVL,
            &mut ctx.env,
            &self.0,
            "net/minecraft/commands/CommandSourceStack",
            "getLevel",
            "()Lnet/minecraft/server/level/ServerLevel;",
            &[],
        )?;
        Ok(ServerLevel::from_jobject(val.l()?))
    }

    pub fn get_player(
        &self,
        ctx: &mut JvmContext<'local>,
    ) -> Result<Option<ServerPlayer<'local>>, FabricError> {
        static GET_PLAYER: OnceLock<CachedMethodId> = OnceLock::new();
        let val = call_method_cached(
            &GET_PLAYER,
            &mut ctx.env,
            &self.0,
            "net/minecraft/commands/CommandSourceStack",
            "getPlayer",
            "()Lnet/minecraft/server/level/ServerPlayer;",
            &[],
        )?;
        let obj = val.l()?;
        if obj.is_null() {
            Ok(None)
        } else {
            Ok(Some(ServerPlayer::from_jobject(obj)))
        }
    }
}

impl<'local> AsRef<JObject<'local>> for CommandSourceStack<'local> {
    fn as_ref(&self) -> &JObject<'local> {
        &self.0
    }
}

impl<'local> McObject<'local> for CommandSourceStack<'local> {
    const JAVA_CLASS: &'static str = "net/minecraft/commands/CommandSourceStack";
    fn from_jobject(obj: JObject<'local>) -> Self {
        Self(obj)
    }
}

#[repr(transparent)]
#[derive(Debug)]
pub struct CommandContext<'local>(JObject<'local>);

impl<'local> CommandContext<'local> {
    pub fn get_source(
        &self,
        ctx: &mut JvmContext<'local>,
    ) -> Result<CommandSourceStack<'local>, FabricError> {
        static GET_SRC: OnceLock<CachedMethodId> = OnceLock::new();
        let val = call_method_cached(
            &GET_SRC,
            &mut ctx.env,
            &self.0,
            "com/mojang/brigadier/context/CommandContext",
            "getSource",
            "()Ljava/lang/Object;",
            &[],
        )?;
        Ok(CommandSourceStack(val.l()?))
    }

    pub fn get_string(
        &self,
        ctx: &mut JvmContext<'local>,
        name: &str,
    ) -> Result<String, FabricError> {
        static GET_STR: OnceLock<CachedStaticMethodId> = OnceLock::new();
        let name_j = ctx.new_string(name)?;
        let val = call_static_method_cached(
            &GET_STR,
            &mut ctx.env,
            "com/mojang/brigadier/arguments/StringArgumentType",
            "getString",
            "(Lcom/mojang/brigadier/context/CommandContext;Ljava/lang/String;)Ljava/lang/String;",
            &[JValue::Object(&self.0), JValue::Object(&name_j.into())],
        )?;
        let obj = val.l()?;
        ctx.get_string(&obj)
    }

    pub fn get_integer(
        &self,
        ctx: &mut JvmContext<'local>,
        name: &str,
    ) -> Result<i32, FabricError> {
        static GET_INT: OnceLock<CachedStaticMethodId> = OnceLock::new();
        let name_j = ctx.new_string(name)?;
        Ok(call_static_method_cached(
            &GET_INT,
            &mut ctx.env,
            "com/mojang/brigadier/arguments/IntegerArgumentType",
            "getInteger",
            "(Lcom/mojang/brigadier/context/CommandContext;Ljava/lang/String;)I",
            &[JValue::Object(&self.0), JValue::Object(&name_j.into())],
        )?
        .i()?)
    }

    pub fn get_long(&self, ctx: &mut JvmContext<'local>, name: &str) -> Result<i64, FabricError> {
        static GET_LONG: OnceLock<CachedStaticMethodId> = OnceLock::new();
        let name_j = ctx.new_string(name)?;
        Ok(call_static_method_cached(
            &GET_LONG,
            &mut ctx.env,
            "com/mojang/brigadier/arguments/LongArgumentType",
            "getLong",
            "(Lcom/mojang/brigadier/context/CommandContext;Ljava/lang/String;)J",
            &[JValue::Object(&self.0), JValue::Object(&name_j.into())],
        )?
        .j()?)
    }

    pub fn get_float(&self, ctx: &mut JvmContext<'local>, name: &str) -> Result<f32, FabricError> {
        static GET_FLOAT: OnceLock<CachedStaticMethodId> = OnceLock::new();
        let name_j = ctx.new_string(name)?;
        Ok(call_static_method_cached(
            &GET_FLOAT,
            &mut ctx.env,
            "com/mojang/brigadier/arguments/FloatArgumentType",
            "getFloat",
            "(Lcom/mojang/brigadier/context/CommandContext;Ljava/lang/String;)F",
            &[JValue::Object(&self.0), JValue::Object(&name_j.into())],
        )?
        .f()?)
    }

    pub fn get_double(
        &self,
        ctx: &mut JvmContext<'local>,
        name: &str,
    ) -> Result<f64, FabricError> {
        static GET_DOUBLE: OnceLock<CachedStaticMethodId> = OnceLock::new();
        let name_j = ctx.new_string(name)?;
        Ok(call_static_method_cached(
            &GET_DOUBLE,
            &mut ctx.env,
            "com/mojang/brigadier/arguments/DoubleArgumentType",
            "getDouble",
            "(Lcom/mojang/brigadier/context/CommandContext;Ljava/lang/String;)D",
            &[JValue::Object(&self.0), JValue::Object(&name_j.into())],
        )?
        .d()?)
    }

    pub fn get_bool(&self, ctx: &mut JvmContext<'local>, name: &str) -> Result<bool, FabricError> {
        static GET_BOOL: OnceLock<CachedStaticMethodId> = OnceLock::new();
        let name_j = ctx.new_string(name)?;
        Ok(call_static_method_cached(
            &GET_BOOL,
            &mut ctx.env,
            "com/mojang/brigadier/arguments/BoolArgumentType",
            "getBool",
            "(Lcom/mojang/brigadier/context/CommandContext;Ljava/lang/String;)Z",
            &[JValue::Object(&self.0), JValue::Object(&name_j.into())],
        )?
        .z()?)
    }

    pub fn get_block_pos(
        &self,
        ctx: &mut JvmContext<'local>,
        name: &str,
    ) -> Result<BlockPos<'local>, FabricError> {
        static GET_POS: OnceLock<CachedStaticMethodId> = OnceLock::new();
        let name_j = ctx.new_string(name)?;
        let val = call_static_method_cached(
            &GET_POS,
            &mut ctx.env,
            "net/minecraft/commands/arguments/coordinates/BlockPosArgument",
            "getBlockPos",
            "(Lcom/mojang/brigadier/context/CommandContext;Ljava/lang/String;)Lnet/minecraft/core/BlockPos;",
            &[JValue::Object(&self.0), JValue::Object(&name_j.into())],
        )?;
        Ok(BlockPos::from_jobject(val.l()?))
    }
}

impl<'local> AsRef<JObject<'local>> for CommandContext<'local> {
    fn as_ref(&self) -> &JObject<'local> {
        &self.0
    }
}

impl<'local> McObject<'local> for CommandContext<'local> {
    const JAVA_CLASS: &'static str = "com/mojang/brigadier/context/CommandContext";
    fn from_jobject(obj: JObject<'local>) -> Self {
        Self(obj)
    }
}

#[repr(transparent)]
#[derive(Debug)]
pub struct ArgumentBuilder<'local>(JObject<'local>);

impl<'local> ArgumentBuilder<'local> {
    pub fn then(
        self,
        ctx: &mut JvmContext<'local>,
        child: ArgumentBuilder<'local>,
    ) -> Result<Self, FabricError> {
        static THEN_ID: OnceLock<CachedMethodId> = OnceLock::new();
        let val = call_method_cached(
            &THEN_ID,
            &mut ctx.env,
            &self.0,
            "com/mojang/brigadier/builder/ArgumentBuilder",
            "then",
            "(Lcom/mojang/brigadier/builder/ArgumentBuilder;)Lcom/mojang/brigadier/builder/ArgumentBuilder;",
            &[JValue::Object(&child.0)],
        )?;
        Ok(Self(val.l()?))
    }

    pub fn executes<F>(
        self,
        ctx: &mut JvmContext<'local>,
        mut handler: F,
    ) -> Result<Self, FabricError>
    where
        F: for<'a> FnMut(&mut JvmContext<'a>, &CommandContext<'a>) -> Result<i32, FabricError>
            + Send
            + 'static,
    {
        let closure = obj_closure(move |env, args| {
            let mut inner = JvmContext::from_env(unsafe { JNIEnv::from_raw(env.get_raw()) }?);
            let cmd_ctx = CommandContext::from_jobject(unsafe { JObject::from_raw(args[0].as_raw()) });
            let code = handler(&mut inner, &cmd_ctx);
            std::mem::forget(cmd_ctx);
            let int_cls = inner.env.find_class("java/lang/Integer")?;
            let boxed = inner
                .env
                .call_static_method(
                    int_cls,
                    "valueOf",
                    "(I)Ljava/lang/Integer;",
                    &[JValue::Int(code?)],
                )?
                .l()?;
            Ok(boxed)
        });
        let proxy = create_dynamic_proxy(&mut ctx.env, "com/mojang/brigadier/Command", closure)?;
        static EXEC_ID: OnceLock<CachedMethodId> = OnceLock::new();
        let val = call_method_cached(
            &EXEC_ID,
            &mut ctx.env,
            &self.0,
            "com/mojang/brigadier/builder/ArgumentBuilder",
            "executes",
            "(Lcom/mojang/brigadier/Command;)Lcom/mojang/brigadier/builder/ArgumentBuilder;",
            &[JValue::Object(&proxy)],
        )?;
        Ok(Self(val.l()?))
    }

    pub fn requires<F>(
        self,
        ctx: &mut JvmContext<'local>,
        mut pred: F,
    ) -> Result<Self, FabricError>
    where
        F: for<'a> FnMut(&mut JvmContext<'a>, &CommandSourceStack<'a>) -> Result<bool, FabricError>
            + Send
            + 'static,
    {
        let closure = obj_closure(move |env, args| {
            let mut inner = JvmContext::from_env(unsafe { JNIEnv::from_raw(env.get_raw()) }?);
            let src = CommandSourceStack::from_jobject(unsafe { JObject::from_raw(args[0].as_raw()) });
            let ok = pred(&mut inner, &src);
            std::mem::forget(src);
            let bool_cls = inner.env.find_class("java/lang/Boolean")?;
            let boxed = inner
                .env
                .call_static_method(
                    bool_cls,
                    "valueOf",
                    "(Z)Ljava/lang/Boolean;",
                    &[JValue::Bool(u8::from(ok?))],
                )?
                .l()?;
            Ok(boxed)
        });
        let proxy = create_dynamic_proxy(&mut ctx.env, "java/util/function/Predicate", closure)?;
        static REQ_ID: OnceLock<CachedMethodId> = OnceLock::new();
        let val = call_method_cached(
            &REQ_ID,
            &mut ctx.env,
            &self.0,
            "com/mojang/brigadier/builder/ArgumentBuilder",
            "requires",
            "(Ljava/util/function/Predicate;)Lcom/mojang/brigadier/builder/ArgumentBuilder;",
            &[JValue::Object(&proxy)],
        )?;
        Ok(Self(val.l()?))
    }
}

pub trait ArgumentBuilderExt<'local>: Sized {
    fn into_builder(self) -> ArgumentBuilder<'local>;
}

impl<'local> ArgumentBuilderExt<'local> for ArgumentBuilder<'local> {
    fn into_builder(self) -> ArgumentBuilder<'local> {
        self
    }
}

pub fn literal<'local>(
    ctx: &mut JvmContext<'local>,
    name: &str,
) -> Result<ArgumentBuilder<'local>, FabricError> {
    static LIT_ID: OnceLock<CachedStaticMethodId> = OnceLock::new();
    let jstr = ctx.new_string(name)?;
    let val = call_static_method_cached(
        &LIT_ID,
        &mut ctx.env,
        "net/minecraft/commands/Commands",
        "literal",
        "(Ljava/lang/String;)Lcom/mojang/brigadier/builder/LiteralArgumentBuilder;",
        &[JValue::Object(&jstr.into())],
    )?;
    Ok(ArgumentBuilder(val.l()?))
}

pub fn argument<'local>(
    ctx: &mut JvmContext<'local>,
    name: &str,
    arg_type: &JObject<'local>,
) -> Result<ArgumentBuilder<'local>, FabricError> {
    static ARG_ID: OnceLock<CachedStaticMethodId> = OnceLock::new();
    let jstr = ctx.new_string(name)?;
    let val = call_static_method_cached(
        &ARG_ID,
        &mut ctx.env,
        "net/minecraft/commands/Commands",
        "argument",
        "(Ljava/lang/String;Lcom/mojang/brigadier/arguments/ArgumentType;)Lcom/mojang/brigadier/builder/RequiredArgumentBuilder;",
        &[JValue::Object(&jstr.into()), JValue::Object(arg_type)],
    )?;
    Ok(ArgumentBuilder(val.l()?))
}

fn static_arg_factory<'local>(
    ctx: &mut JvmContext<'local>,
    cell: &'static OnceLock<CachedStaticMethodId>,
    cls: &str,
    method: &str,
    desc: &str,
    args: &[JValue],
) -> Result<JObject<'local>, FabricError> {
    Ok(call_static_method_cached(cell, &mut ctx.env, cls, method, desc, args)?.l()?)
}

pub fn word<'local>(ctx: &mut JvmContext<'local>) -> Result<JObject<'local>, FabricError> {
    static ID: OnceLock<CachedStaticMethodId> = OnceLock::new();
    static_arg_factory(
        ctx,
        &ID,
        "com/mojang/brigadier/arguments/StringArgumentType",
        "word",
        "()Lcom/mojang/brigadier/arguments/StringArgumentType;",
        &[],
    )
}

pub fn string<'local>(ctx: &mut JvmContext<'local>) -> Result<JObject<'local>, FabricError> {
    static ID: OnceLock<CachedStaticMethodId> = OnceLock::new();
    static_arg_factory(
        ctx,
        &ID,
        "com/mojang/brigadier/arguments/StringArgumentType",
        "string",
        "()Lcom/mojang/brigadier/arguments/StringArgumentType;",
        &[],
    )
}

pub fn greedy_string<'local>(
    ctx: &mut JvmContext<'local>,
) -> Result<JObject<'local>, FabricError> {
    static ID: OnceLock<CachedStaticMethodId> = OnceLock::new();
    static_arg_factory(
        ctx,
        &ID,
        "com/mojang/brigadier/arguments/StringArgumentType",
        "greedyString",
        "()Lcom/mojang/brigadier/arguments/StringArgumentType;",
        &[],
    )
}

pub fn integer<'local>(ctx: &mut JvmContext<'local>) -> Result<JObject<'local>, FabricError> {
    static ID: OnceLock<CachedStaticMethodId> = OnceLock::new();
    static_arg_factory(
        ctx,
        &ID,
        "com/mojang/brigadier/arguments/IntegerArgumentType",
        "integer",
        "()Lcom/mojang/brigadier/arguments/IntegerArgumentType;",
        &[],
    )
}

pub fn integer_min<'local>(
    ctx: &mut JvmContext<'local>,
    min: i32,
) -> Result<JObject<'local>, FabricError> {
    static ID: OnceLock<CachedStaticMethodId> = OnceLock::new();
    static_arg_factory(
        ctx,
        &ID,
        "com/mojang/brigadier/arguments/IntegerArgumentType",
        "integer",
        "(I)Lcom/mojang/brigadier/arguments/IntegerArgumentType;",
        &[JValue::Int(min)],
    )
}

pub fn integer_range<'local>(
    ctx: &mut JvmContext<'local>,
    min: i32,
    max: i32,
) -> Result<JObject<'local>, FabricError> {
    static ID: OnceLock<CachedStaticMethodId> = OnceLock::new();
    static_arg_factory(
        ctx,
        &ID,
        "com/mojang/brigadier/arguments/IntegerArgumentType",
        "integer",
        "(II)Lcom/mojang/brigadier/arguments/IntegerArgumentType;",
        &[JValue::Int(min), JValue::Int(max)],
    )
}

pub fn long_arg<'local>(ctx: &mut JvmContext<'local>) -> Result<JObject<'local>, FabricError> {
    static ID: OnceLock<CachedStaticMethodId> = OnceLock::new();
    static_arg_factory(
        ctx,
        &ID,
        "com/mojang/brigadier/arguments/LongArgumentType",
        "longArg",
        "()Lcom/mojang/brigadier/arguments/LongArgumentType;",
        &[],
    )
}

pub fn float_arg<'local>(ctx: &mut JvmContext<'local>) -> Result<JObject<'local>, FabricError> {
    static ID: OnceLock<CachedStaticMethodId> = OnceLock::new();
    static_arg_factory(
        ctx,
        &ID,
        "com/mojang/brigadier/arguments/FloatArgumentType",
        "floatArg",
        "()Lcom/mojang/brigadier/arguments/FloatArgumentType;",
        &[],
    )
}

pub fn double_arg<'local>(ctx: &mut JvmContext<'local>) -> Result<JObject<'local>, FabricError> {
    static ID: OnceLock<CachedStaticMethodId> = OnceLock::new();
    static_arg_factory(
        ctx,
        &ID,
        "com/mojang/brigadier/arguments/DoubleArgumentType",
        "doubleArg",
        "()Lcom/mojang/brigadier/arguments/DoubleArgumentType;",
        &[],
    )
}

pub fn bool_arg<'local>(ctx: &mut JvmContext<'local>) -> Result<JObject<'local>, FabricError> {
    static ID: OnceLock<CachedStaticMethodId> = OnceLock::new();
    static_arg_factory(
        ctx,
        &ID,
        "com/mojang/brigadier/arguments/BoolArgumentType",
        "bool",
        "()Lcom/mojang/brigadier/arguments/BoolArgumentType;",
        &[],
    )
}

pub fn block_pos<'local>(ctx: &mut JvmContext<'local>) -> Result<JObject<'local>, FabricError> {
    static ID: OnceLock<CachedStaticMethodId> = OnceLock::new();
    static_arg_factory(
        ctx,
        &ID,
        "net/minecraft/commands/arguments/coordinates/BlockPosArgument",
        "blockPos",
        "()Lnet/minecraft/commands/arguments/coordinates/BlockPosArgument;",
        &[],
    )
}

pub fn entity_arg<'local>(ctx: &mut JvmContext<'local>) -> Result<JObject<'local>, FabricError> {
    static ID: OnceLock<CachedStaticMethodId> = OnceLock::new();
    static_arg_factory(
        ctx,
        &ID,
        "net/minecraft/commands/arguments/EntityArgument",
        "entity",
        "()Lnet/minecraft/commands/arguments/EntityArgument;",
        &[],
    )
}

pub fn identifier_arg<'local>(
    ctx: &mut JvmContext<'local>,
) -> Result<JObject<'local>, FabricError> {
    let cls = if ctx.has_class("net/minecraft/commands/arguments/IdentifierArgument") {
        "net/minecraft/commands/arguments/IdentifierArgument"
    } else {
        "net/minecraft/commands/arguments/ResourceLocationArgument"
    };
    static ID: OnceLock<CachedStaticMethodId> = OnceLock::new();
    static_arg_factory(ctx, &ID, cls, "id", &format!("()L{cls};"), &[])
}

#[repr(transparent)]
#[derive(Debug)]
pub struct CommandDispatcher<'local>(JObject<'local>);

impl<'local> CommandDispatcher<'local> {
    pub fn register(
        &self,
        ctx: &mut JvmContext<'local>,
        root: ArgumentBuilder<'local>,
    ) -> Result<(), FabricError> {
        static REG_ID: OnceLock<CachedMethodId> = OnceLock::new();
        call_method_cached(
            &REG_ID,
            &mut ctx.env,
            &self.0,
            "com/mojang/brigadier/CommandDispatcher",
            "register",
            "(Lcom/mojang/brigadier/builder/LiteralArgumentBuilder;)Lcom/mojang/brigadier/tree/LiteralCommandNode;",
            &[JValue::Object(&root.0)],
        )?;
        Ok(())
    }
}

#[repr(transparent)]
#[derive(Debug)]
pub struct CommandBuildContext<'local>(pub JObject<'local>);

#[repr(transparent)]
#[derive(Debug)]
pub struct CommandSelection<'local>(pub JObject<'local>);

pub struct CommandRegistrationCallback;

impl CommandRegistrationCallback {
    pub fn register<F>(ctx: &mut JvmContext<'_>, mut f: F) -> Result<(), FabricError>
    where
        F: for<'a> FnMut(
                &mut JvmContext<'a>,
                &CommandDispatcher<'a>,
                &CommandBuildContext<'a>,
                &CommandSelection<'a>,
            ) -> Result<(), FabricError>
            + Send
            + 'static,
    {
        let closure = void_closure(move |env: &mut JNIEnv, args: &[JObject]| {
            let mut inner = JvmContext::from_env(unsafe { JNIEnv::from_raw(env.get_raw()) }?);
            let disp = CommandDispatcher(unsafe { JObject::from_raw(args[0].as_raw()) });
            let bctx = CommandBuildContext(unsafe { JObject::from_raw(args[1].as_raw()) });
            let sel = CommandSelection(unsafe { JObject::from_raw(args[2].as_raw()) });
            let r = f(&mut inner, &disp, &bctx, &sel);
            std::mem::forget(disp);
            std::mem::forget(bctx);
            std::mem::forget(sel);
            r
        });
        register_static_fabric_event(
            &mut ctx.env,
            "net/fabricmc/fabric/api/command/v2/CommandRegistrationCallback",
            "EVENT",
            "net/fabricmc/fabric/api/command/v2/CommandRegistrationCallback",
            closure,
        )
    }

    pub fn register_client<F>(ctx: &mut JvmContext<'_>, mut f: F) -> Result<(), FabricError>
    where
        F: for<'a> FnMut(
                &mut JvmContext<'a>,
                &CommandDispatcher<'a>,
                &CommandBuildContext<'a>,
            ) -> Result<(), FabricError>
            + Send
            + 'static,
    {
        if ctx.env_type() != EnvType::Client {
            return Ok(());
        }
        let closure = void_closure(move |env: &mut JNIEnv, args: &[JObject]| {
            let mut inner = JvmContext::from_env(unsafe { JNIEnv::from_raw(env.get_raw()) }?);
            let disp = CommandDispatcher(unsafe { JObject::from_raw(args[0].as_raw()) });
            let bctx = CommandBuildContext(unsafe { JObject::from_raw(args[1].as_raw()) });
            let r = f(&mut inner, &disp, &bctx);
            std::mem::forget(disp);
            std::mem::forget(bctx);
            r
        });
        register_static_fabric_event(
            &mut ctx.env,
            "net/fabricmc/fabric/api/client/command/v2/ClientCommandRegistrationCallback",
            "EVENT",
            "net/fabricmc/fabric/api/client/command/v2/ClientCommandRegistrationCallback",
            closure,
        )
    }
}
