//! Fabric data attachments (`AttachmentRegistry`), Transfer API storage facades
//! (`ItemStorage`, `FluidStorage`), loot tables (`LootTableEvents`), resource reloading
//! (`ResourceLoader`), and permission checks (`Permissions::check` with vanilla fallback).

use std::sync::OnceLock;

use jni::objects::{JObject, JValue};
use jni::JNIEnv;

use crate::api::base::{identifier_java_class, Identifier};
use crate::api::registry::BlockEntityType;
use crate::api::world::{BlockPos, BlockState, Direction, Level};
use crate::error::FabricError;
use crate::events::{
    create_dynamic_proxy, create_named_dynamic_proxy, obj_closure, register_static_fabric_event,
    void_closure,
};
use crate::jni_cache::{
    call_method_cached, call_static_method_cached, new_object_cached, CachedMethodId,
    CachedStaticMethodId,
};
use crate::runtime::{JvmContext, McObject};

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

// ---------------------------------------------------------------------------
// Fabric Transfer API: Storage, StorageView, BlockApiLookup, ItemStorage, FluidStorage
// ---------------------------------------------------------------------------

/// Wrapper for `net.fabricmc.fabric.api.transfer.v1.storage.Storage<T>`.
#[repr(transparent)]
#[derive(Debug)]
pub struct Storage<'local>(pub JObject<'local>);

impl<'local> Storage<'local> {
    pub fn empty(ctx: &mut JvmContext<'local>) -> Result<Self, FabricError> {
        static MID: OnceLock<CachedStaticMethodId> = OnceLock::new();
        let obj = call_static_method_cached(
            &MID,
            &mut ctx.env,
            "net/fabricmc/fabric/api/transfer/v1/storage/Storage",
            "empty",
            "()Lnet/fabricmc/fabric/api/transfer/v1/storage/Storage;",
            &[],
        )?
        .l()?;
        Ok(Self(obj))
    }

    pub fn supports_insertion(&self, ctx: &mut JvmContext<'local>) -> Result<bool, FabricError> {
        static MID: OnceLock<CachedMethodId> = OnceLock::new();
        Ok(call_method_cached(
            &MID,
            &mut ctx.env,
            &self.0,
            "net/fabricmc/fabric/api/transfer/v1/storage/Storage",
            "supportsInsertion",
            "()Z",
            &[],
        )?
        .z()?)
    }

    pub fn supports_extraction(&self, ctx: &mut JvmContext<'local>) -> Result<bool, FabricError> {
        static MID: OnceLock<CachedMethodId> = OnceLock::new();
        Ok(call_method_cached(
            &MID,
            &mut ctx.env,
            &self.0,
            "net/fabricmc/fabric/api/transfer/v1/storage/Storage",
            "supportsExtraction",
            "()Z",
            &[],
        )?
        .z()?)
    }

    pub fn insert(
        &self,
        ctx: &mut JvmContext<'local>,
        resource_variant: &JObject<'local>,
        max_amount: i64,
        transaction: &JObject<'local>,
    ) -> Result<i64, FabricError> {
        static MID: OnceLock<CachedMethodId> = OnceLock::new();
        Ok(call_method_cached(
            &MID,
            &mut ctx.env,
            &self.0,
            "net/fabricmc/fabric/api/transfer/v1/storage/Storage",
            "insert",
            "(Ljava/lang/Object;JLnet/fabricmc/fabric/api/transfer/v1/transaction/TransactionContext;)J",
            &[
                JValue::Object(resource_variant),
                JValue::Long(max_amount),
                JValue::Object(transaction),
            ],
        )?
        .j()?)
    }

    pub fn extract(
        &self,
        ctx: &mut JvmContext<'local>,
        resource_variant: &JObject<'local>,
        max_amount: i64,
        transaction: &JObject<'local>,
    ) -> Result<i64, FabricError> {
        static MID: OnceLock<CachedMethodId> = OnceLock::new();
        Ok(call_method_cached(
            &MID,
            &mut ctx.env,
            &self.0,
            "net/fabricmc/fabric/api/transfer/v1/storage/Storage",
            "extract",
            "(Ljava/lang/Object;JLnet/fabricmc/fabric/api/transfer/v1/transaction/TransactionContext;)J",
            &[
                JValue::Object(resource_variant),
                JValue::Long(max_amount),
                JValue::Object(transaction),
            ],
        )?
        .j()?)
    }

    pub fn get_version(&self, ctx: &mut JvmContext<'local>) -> Result<i64, FabricError> {
        static MID: OnceLock<CachedMethodId> = OnceLock::new();
        Ok(call_method_cached(
            &MID,
            &mut ctx.env,
            &self.0,
            "net/fabricmc/fabric/api/transfer/v1/storage/Storage",
            "getVersion",
            "()J",
            &[],
        )?
        .j()?)
    }
}

impl<'local> AsRef<JObject<'local>> for Storage<'local> {
    fn as_ref(&self) -> &JObject<'local> {
        &self.0
    }
}

impl<'local> McObject<'local> for Storage<'local> {
    const JAVA_CLASS: &'static str = "net/fabricmc/fabric/api/transfer/v1/storage/Storage";
    fn from_jobject(obj: JObject<'local>) -> Self {
        Self(obj)
    }
}

/// Wrapper for `net.fabricmc.fabric.api.transfer.v1.storage.StorageView<T>`.
#[repr(transparent)]
#[derive(Debug)]
pub struct StorageView<'local>(pub JObject<'local>);

impl<'local> StorageView<'local> {
    pub fn is_resource_blank(&self, ctx: &mut JvmContext<'local>) -> Result<bool, FabricError> {
        static MID: OnceLock<CachedMethodId> = OnceLock::new();
        Ok(call_method_cached(
            &MID,
            &mut ctx.env,
            &self.0,
            "net/fabricmc/fabric/api/transfer/v1/storage/StorageView",
            "isResourceBlank",
            "()Z",
            &[],
        )?
        .z()?)
    }

    pub fn get_resource(&self, ctx: &mut JvmContext<'local>) -> Result<JObject<'local>, FabricError> {
        static MID: OnceLock<CachedMethodId> = OnceLock::new();
        Ok(call_method_cached(
            &MID,
            &mut ctx.env,
            &self.0,
            "net/fabricmc/fabric/api/transfer/v1/storage/StorageView",
            "getResource",
            "()Ljava/lang/Object;",
            &[],
        )?
        .l()?)
    }

    pub fn get_amount(&self, ctx: &mut JvmContext<'local>) -> Result<i64, FabricError> {
        static MID: OnceLock<CachedMethodId> = OnceLock::new();
        Ok(call_method_cached(
            &MID,
            &mut ctx.env,
            &self.0,
            "net/fabricmc/fabric/api/transfer/v1/storage/StorageView",
            "getAmount",
            "()J",
            &[],
        )?
        .j()?)
    }

    pub fn get_capacity(&self, ctx: &mut JvmContext<'local>) -> Result<i64, FabricError> {
        static MID: OnceLock<CachedMethodId> = OnceLock::new();
        Ok(call_method_cached(
            &MID,
            &mut ctx.env,
            &self.0,
            "net/fabricmc/fabric/api/transfer/v1/storage/StorageView",
            "getCapacity",
            "()J",
            &[],
        )?
        .j()?)
    }
}

impl<'local> AsRef<JObject<'local>> for StorageView<'local> {
    fn as_ref(&self) -> &JObject<'local> {
        &self.0
    }
}

impl<'local> McObject<'local> for StorageView<'local> {
    const JAVA_CLASS: &'static str = "net/fabricmc/fabric/api/transfer/v1/storage/StorageView";
    fn from_jobject(obj: JObject<'local>) -> Self {
        Self(obj)
    }
}

/// Wrapper for `net.fabricmc.fabric.api.lookup.v1.block.BlockApiLookup<A, C>`.
#[repr(transparent)]
#[derive(Debug)]
pub struct BlockApiLookup<'local>(pub JObject<'local>);

impl<'local> BlockApiLookup<'local> {
    pub fn get(
        ctx: &mut JvmContext<'local>,
        id: &Identifier,
        api_class_internal: &str,
        context_class_internal: &str,
    ) -> Result<Self, FabricError> {
        let ident_cls = identifier_java_class(ctx);
        let id_obj = id.to_java(ctx)?;
        let api_cls = ctx.find_class(api_class_internal)?;
        let ctx_cls = ctx.find_class(context_class_internal)?;
        let api_cls_obj: JObject = api_cls.into();
        let ctx_cls_obj: JObject = ctx_cls.into();
        static MID: OnceLock<CachedStaticMethodId> = OnceLock::new();
        let obj = call_static_method_cached(
            &MID,
            &mut ctx.env,
            "net/fabricmc/fabric/api/lookup/v1/block/BlockApiLookup",
            "get",
            &format!("(L{ident_cls};Ljava/lang/Class;Ljava/lang/Class;)Lnet/fabricmc/fabric/api/lookup/v1/block/BlockApiLookup;"),
            &[
                JValue::Object(&id_obj),
                JValue::Object(&api_cls_obj),
                JValue::Object(&ctx_cls_obj),
            ],
        )?
        .l()?;
        Ok(Self(obj))
    }

    pub fn find(
        &self,
        ctx: &mut JvmContext<'local>,
        level: &Level<'local>,
        pos: &BlockPos<'local>,
        context_obj: Option<&JObject<'local>>,
    ) -> Result<Option<JObject<'local>>, FabricError> {
        let null_obj = JObject::null();
        let cobj = context_obj.unwrap_or(&null_obj);
        static MID: OnceLock<CachedMethodId> = OnceLock::new();
        let res = call_method_cached(
            &MID,
            &mut ctx.env,
            &self.0,
            "net/fabricmc/fabric/api/lookup/v1/block/BlockApiLookup",
            "find",
            "(Lnet/minecraft/world/level/Level;Lnet/minecraft/core/BlockPos;Ljava/lang/Object;)Ljava/lang/Object;",
            &[
                JValue::Object(level.as_jobject()),
                JValue::Object(pos.as_jobject()),
                JValue::Object(cobj),
            ],
        )?
        .l()?;
        if res.is_null() {
            Ok(None)
        } else {
            Ok(Some(res))
        }
    }

    pub fn register_for_block_entity<F>(
        &self,
        ctx: &mut JvmContext<'local>,
        be_type: &BlockEntityType<'local>,
        mut provider: F,
    ) -> Result<(), FabricError>
    where
        F: for<'a> FnMut(
                &mut JvmContext<'a>,
                &JObject<'a>,
                &JObject<'a>,
            ) -> Result<Option<JObject<'a>>, FabricError>
            + Send
            + 'static,
    {
        let closure = obj_closure(move |env: &mut JNIEnv, args: &[JObject]| {
            let mut inner = JvmContext::from_env(unsafe { JNIEnv::from_raw(env.get_raw()) }?);
            match provider(&mut inner, &args[0], &args[1])? {
                Some(obj) => Ok(obj),
                None => Ok(JObject::null()),
            }
        });
        let proxy = create_dynamic_proxy(
            &mut ctx.env,
            "net/fabricmc/fabric/api/lookup/v1/block/BlockApiLookup$BlockEntityApiProvider",
            closure,
        )?;
        let bet_cls = ctx.find_class("net/minecraft/world/level/block/entity/BlockEntityType")?;
        let arr = ctx.env.new_object_array(1, bet_cls, &be_type.0)?;
        let arr_obj: JObject = arr.into();
        static MID: OnceLock<CachedMethodId> = OnceLock::new();
        call_method_cached(
            &MID,
            &mut ctx.env,
            &self.0,
            "net/fabricmc/fabric/api/lookup/v1/block/BlockApiLookup",
            "registerForBlockEntities",
            "(Lnet/fabricmc/fabric/api/lookup/v1/block/BlockApiLookup$BlockEntityApiProvider;[Lnet/minecraft/world/level/block/entity/BlockEntityType;)V",
            &[JValue::Object(&proxy), JValue::Object(&arr_obj)],
        )?;
        Ok(())
    }

    pub fn register_fallback<F>(
        &self,
        ctx: &mut JvmContext<'local>,
        mut provider: F,
    ) -> Result<(), FabricError>
    where
        F: for<'a> FnMut(
                &mut JvmContext<'a>,
                &Level<'a>,
                &BlockPos<'a>,
                &BlockState<'a>,
                &JObject<'a>,
                &JObject<'a>,
            ) -> Result<Option<JObject<'a>>, FabricError>
            + Send
            + 'static,
    {
        let closure = obj_closure(move |env: &mut JNIEnv, args: &[JObject]| {
            let mut inner = JvmContext::from_env(unsafe { JNIEnv::from_raw(env.get_raw()) }?);
            let lvl = inner.borrow::<Level>(&args[0]);
            let pos = inner.borrow::<BlockPos>(&args[1]);
            let state = inner.borrow::<BlockState>(&args[2]);
            match provider(&mut inner, &lvl, &pos, &state, &args[3], &args[4])? {
                Some(obj) => Ok(obj),
                None => Ok(JObject::null()),
            }
        });
        let proxy = create_dynamic_proxy(
            &mut ctx.env,
            "net/fabricmc/fabric/api/lookup/v1/block/BlockApiLookup$BlockApiProvider",
            closure,
        )?;
        static MID: OnceLock<CachedMethodId> = OnceLock::new();
        call_method_cached(
            &MID,
            &mut ctx.env,
            &self.0,
            "net/fabricmc/fabric/api/lookup/v1/block/BlockApiLookup",
            "registerFallback",
            "(Lnet/fabricmc/fabric/api/lookup/v1/block/BlockApiLookup$BlockApiProvider;)V",
            &[JValue::Object(&proxy)],
        )?;
        Ok(())
    }
}

impl<'local> AsRef<JObject<'local>> for BlockApiLookup<'local> {
    fn as_ref(&self) -> &JObject<'local> {
        &self.0
    }
}

impl<'local> McObject<'local> for BlockApiLookup<'local> {
    const JAVA_CLASS: &'static str = "net/fabricmc/fabric/api/lookup/v1/block/BlockApiLookup";
    fn from_jobject(obj: JObject<'local>) -> Self {
        Self(obj)
    }
}

fn static_sided_lookup<'local>(
    ctx: &mut JvmContext<'local>,
    holder_class: &str,
) -> Result<BlockApiLookup<'local>, FabricError> {
    let cls = ctx.find_class(holder_class)?;
    let desc = "Lnet/fabricmc/fabric/api/lookup/v1/block/BlockApiLookup;";
    let val = ctx.env.get_static_field(cls, "SIDED", desc)?;
    Ok(BlockApiLookup(val.l()?))
}

fn find_sided_storage<'local>(
    ctx: &mut JvmContext<'local>,
    holder_class: &str,
    level: &Level<'local>,
    pos: &BlockPos<'local>,
    side: Option<Direction>,
) -> Result<Option<Storage<'local>>, FabricError> {
    let lookup = static_sided_lookup(ctx, holder_class)?;
    let side_obj = match side {
        Some(dir) => Some(dir.to_java(ctx)?),
        None => None,
    };
    Ok(lookup.find(ctx, level, pos, side_obj.as_ref())?.map(Storage))
}

pub struct ItemStorage;

impl ItemStorage {
    const CLASS: &'static str = "net/fabricmc/fabric/api/transfer/v1/item/ItemStorage";

    pub fn sided_lookup<'local>(
        ctx: &mut JvmContext<'local>,
    ) -> Result<BlockApiLookup<'local>, FabricError> {
        static_sided_lookup(ctx, Self::CLASS)
    }

    pub fn find_sided<'local>(
        ctx: &mut JvmContext<'local>,
        level: &Level<'local>,
        pos: &BlockPos<'local>,
        side: Option<Direction>,
    ) -> Result<Option<Storage<'local>>, FabricError> {
        find_sided_storage(ctx, Self::CLASS, level, pos, side)
    }

    pub fn register_for_block_entity<'local, F>(
        ctx: &mut JvmContext<'local>,
        be_type: &BlockEntityType<'local>,
        provider: F,
    ) -> Result<(), FabricError>
    where
        F: for<'a> FnMut(
                &mut JvmContext<'a>,
                &JObject<'a>,
                &JObject<'a>,
            ) -> Result<Option<Storage<'a>>, FabricError>
            + Send
            + 'static,
    {
        let mut p = provider;
        Self::sided_lookup(ctx)?.register_for_block_entity(ctx, be_type, move |c, be, side| {
            Ok(p(c, be, side)?.map(|s| s.0))
        })
    }

    pub fn register_fallback<'local, F>(
        ctx: &mut JvmContext<'local>,
        provider: F,
    ) -> Result<(), FabricError>
    where
        F: for<'a> FnMut(
                &mut JvmContext<'a>,
                &Level<'a>,
                &BlockPos<'a>,
                &BlockState<'a>,
                &JObject<'a>,
                &JObject<'a>,
            ) -> Result<Option<Storage<'a>>, FabricError>
            + Send
            + 'static,
    {
        let mut p = provider;
        Self::sided_lookup(ctx)?.register_fallback(ctx, move |c, lvl, pos, st, be, side| {
            Ok(p(c, lvl, pos, st, be, side)?.map(|s| s.0))
        })
    }
}

pub struct FluidStorage;

impl FluidStorage {
    const CLASS: &'static str = "net/fabricmc/fabric/api/transfer/v1/fluid/FluidStorage";

    pub fn sided_lookup<'local>(
        ctx: &mut JvmContext<'local>,
    ) -> Result<BlockApiLookup<'local>, FabricError> {
        static_sided_lookup(ctx, Self::CLASS)
    }

    pub fn find_sided<'local>(
        ctx: &mut JvmContext<'local>,
        level: &Level<'local>,
        pos: &BlockPos<'local>,
        side: Option<Direction>,
    ) -> Result<Option<Storage<'local>>, FabricError> {
        find_sided_storage(ctx, Self::CLASS, level, pos, side)
    }

    pub fn register_fallback<'local, F>(
        ctx: &mut JvmContext<'local>,
        provider: F,
    ) -> Result<(), FabricError>
    where
        F: for<'a> FnMut(
                &mut JvmContext<'a>,
                &Level<'a>,
                &BlockPos<'a>,
                &BlockState<'a>,
                &JObject<'a>,
                &JObject<'a>,
            ) -> Result<Option<Storage<'a>>, FabricError>
            + Send
            + 'static,
    {
        let mut p = provider;
        Self::sided_lookup(ctx)?.register_fallback(ctx, move |c, lvl, pos, st, be, side| {
            Ok(p(c, lvl, pos, st, be, side)?.map(|s| s.0))
        })
    }
}

// ---------------------------------------------------------------------------
// Permissions::check with cached LuckPerms lookup and cross-version vanilla fallback
// ---------------------------------------------------------------------------

pub struct Permissions;

impl Permissions {
    pub fn check<'local>(
        ctx: &mut JvmContext<'local>,
        source: &JObject<'local>,
        perm: &str,
        fallback_level: i32,
    ) -> Result<bool, FabricError> {
        static HAS_FABRIC_PERMS: OnceLock<bool> = OnceLock::new();
        let has_api =
            *HAS_FABRIC_PERMS.get_or_init(|| ctx.has_class("me/lucko/fabric/api/permissions/v0/Permissions"));
        if has_api {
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
                Ok(v) => return Ok(v.z()?),
                Err(err) => {
                    if !crate::runtime::is_version_mismatch_error(
                        &mut ctx.env,
                        "Permissions::check",
                        &err,
                    ) {
                        return Err(err);
                    }
                }
            }
        }

        // Vanilla fallback: 1.20.1–1.21.10 use `SharedSuggestionProvider.hasPermission(int)`,
        // while 26.3+ uses `CommandSourceStack.permissions().hasPermission(new Permission$HasCommandLevel(PermissionLevel.byId(level)))`.
        ctx.call_with_version_fallback(
            "Permissions::check_vanilla_fallback",
            |c| {
                static HAS_PERM: OnceLock<CachedMethodId> = OnceLock::new();
                Ok(call_method_cached(
                    &HAS_PERM,
                    &mut c.env,
                    source,
                    "net/minecraft/commands/SharedSuggestionProvider",
                    "hasPermission",
                    "(I)Z",
                    &[JValue::Int(fallback_level)],
                )?
                .z()?)
            },
            |c| {
                static GET_PERMS: OnceLock<CachedMethodId> = OnceLock::new();
                static BY_ID: OnceLock<CachedStaticMethodId> = OnceLock::new();
                static HAS_CMD_CTOR: OnceLock<CachedMethodId> = OnceLock::new();
                static SET_HAS_PERM: OnceLock<CachedMethodId> = OnceLock::new();
                let perm_set = call_method_cached(
                    &GET_PERMS,
                    &mut c.env,
                    source,
                    "net/minecraft/commands/CommandSourceStack",
                    "permissions",
                    "()Lnet/minecraft/server/permissions/PermissionSet;",
                    &[],
                )?
                .l()?;
                let lvl = call_static_method_cached(
                    &BY_ID,
                    &mut c.env,
                    "net/minecraft/server/permissions/PermissionLevel",
                    "byId",
                    "(I)Lnet/minecraft/server/permissions/PermissionLevel;",
                    &[JValue::Int(fallback_level.clamp(0, 4))],
                )?
                .l()?;
                let perm_obj = new_object_cached(
                    &HAS_CMD_CTOR,
                    &mut c.env,
                    "net/minecraft/server/permissions/Permission$HasCommandLevel",
                    "(Lnet/minecraft/server/permissions/PermissionLevel;)V",
                    &[JValue::Object(&lvl)],
                )?;
                Ok(call_method_cached(
                    &SET_HAS_PERM,
                    &mut c.env,
                    &perm_set,
                    "net/minecraft/server/permissions/PermissionSet",
                    "hasPermission",
                    "(Lnet/minecraft/server/permissions/Permission;)Z",
                    &[JValue::Object(&perm_obj)],
                )?
                .z()?)
            },
        )
    }
}

// ---------------------------------------------------------------------------
// LootTableEvents (v3 on 1.21+/26.3+ and v2 on 1.20.1)
// ---------------------------------------------------------------------------

/// Context passed into [`LootTableEvents::modify`] across Fabric API `v2` and `v3`.
pub struct LootTableModifyContext<'a, 'local> {
    /// Target identifier (`ResourceKey<LootTable>` in v3, `ResourceLocation` in v2).
    pub key_or_id: &'a JObject<'local>,
    /// Mutable `LootTable$Builder` instance.
    pub table_builder: &'a JObject<'local>,
    /// `LootTableSource` enum value (`isBuiltin()` check supported).
    pub source: &'a JObject<'local>,
    /// Optional `HolderLookup$Provider` (present on Fabric Loot API `v3`).
    pub registries: Option<&'a JObject<'local>>,
    /// `true` when invoked via Fabric Loot API `v3` (`1.21+` / `26.3+`).
    pub is_v3: bool,
}

pub struct LootTableEvents;

impl LootTableEvents {
    /// Registers a loot table modifier adapting automatically between Fabric Loot API `v3` and `v2`.
    pub fn modify<F>(ctx: &mut JvmContext<'_>, f: F) -> Result<(), FabricError>
    where
        F: for<'a, 'b> FnMut(&mut JvmContext<'a>, &LootTableModifyContext<'b, 'a>) -> Result<(), FabricError>
            + Send
            + 'static,
    {
        let cb = std::sync::Arc::new(std::sync::Mutex::new(f));
        let cb_v3 = std::sync::Arc::clone(&cb);
        let cb_v2 = cb;
        ctx.call_with_version_fallback(
            "LootTableEvents::modify",
            |c| {
                let closure = void_closure(move |env: &mut JNIEnv, args: &[JObject]| {
                    let mut inner =
                        JvmContext::from_env(unsafe { JNIEnv::from_raw(env.get_raw()) }?);
                    let info = LootTableModifyContext {
                        key_or_id: &args[0],
                        table_builder: &args[1],
                        source: &args[2],
                        registries: args.get(3),
                        is_v3: true,
                    };
                    let mut guard = cb_v3.lock().map_err(|_| {
                        FabricError::Internal("LootTableEvents callback lock poisoned".into())
                    })?;
                    (*guard)(&mut inner, &info)
                });
                register_static_fabric_event(
                    &mut c.env,
                    "net/fabricmc/fabric/api/loot/v3/LootTableEvents",
                    "MODIFY",
                    "net/fabricmc/fabric/api/loot/v3/LootTableEvents$Modify",
                    closure,
                )
            },
            |c| {
                let closure = void_closure(move |env: &mut JNIEnv, args: &[JObject]| {
                    let mut inner =
                        JvmContext::from_env(unsafe { JNIEnv::from_raw(env.get_raw()) }?);
                    let info = LootTableModifyContext {
                        key_or_id: &args[2],
                        table_builder: &args[3],
                        source: &args[4],
                        registries: None,
                        is_v3: false,
                    };
                    let mut guard = cb_v2.lock().map_err(|_| {
                        FabricError::Internal("LootTableEvents callback lock poisoned".into())
                    })?;
                    (*guard)(&mut inner, &info)
                });
                register_static_fabric_event(
                    &mut c.env,
                    "net/fabricmc/fabric/api/loot/v2/LootTableEvents",
                    "MODIFY",
                    "net/fabricmc/fabric/api/loot/v2/LootTableEvents$Modify",
                    closure,
                )
            },
        )
    }
}

// ---------------------------------------------------------------------------
// ResourceLoader (26.3+ ResourceLoader + 1.20.1–1.21.11 ResourceManagerHelper fallback)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PackType {
    ClientResources,
    ServerData,
}

impl PackType {
    pub fn to_java<'local>(
        self,
        ctx: &mut JvmContext<'local>,
    ) -> Result<JObject<'local>, FabricError> {
        let field = match self {
            PackType::ClientResources => "CLIENT_RESOURCES",
            PackType::ServerData => "SERVER_DATA",
        };
        let desc = "Lnet/minecraft/server/packs/PackType;";
        let cls = ctx.find_class("net/minecraft/server/packs/PackType")?;
        let mapped_field = crate::mappings::remap_field(
            &mut ctx.env,
            "net/minecraft/server/packs/PackType",
            field,
            desc,
        );
        let mapped_desc = crate::mappings::remap_descriptor(&mut ctx.env, desc);
        Ok(ctx
            .env
            .get_static_field(cls, &*mapped_field, &mapped_desc)?
            .l()?)
    }
}

pub struct ResourceLoader;

impl ResourceLoader {
    /// Registers a synchronous resource/data reload listener using Fabric `ResourceLoader` (`26.3+`)
    /// or `ResourceManagerHelper` (`1.20.1–1.21.11`) automatically.
    pub fn register_reload_listener<F>(
        ctx: &mut JvmContext<'_>,
        pack_type: PackType,
        id: &Identifier,
        f: F,
    ) -> Result<(), FabricError>
    where
        F: for<'a> FnMut(&mut JvmContext<'a>, &JObject<'a>) -> Result<(), FabricError>
            + Send
            + 'static,
    {
        let pack_obj = pack_type.to_java(ctx)?;
        let id_owned = id.clone();
        let cb = std::sync::Arc::new(std::sync::Mutex::new(f));
        let cb_new = std::sync::Arc::clone(&cb);
        let cb_old = cb;
        let id_for_old = id_owned.clone();

        ctx.call_with_version_fallback(
            "ResourceLoader::register_reload_listener",
            |c| {
                static GET_RL: OnceLock<CachedStaticMethodId> = OnceLock::new();
                let loader = call_static_method_cached(
                    &GET_RL,
                    &mut c.env,
                    "net/fabricmc/fabric/api/resource/v1/ResourceLoader",
                    "get",
                    "(Lnet/minecraft/server/packs/PackType;)Lnet/fabricmc/fabric/api/resource/v1/ResourceLoader;",
                    &[JValue::Object(&pack_obj)],
                )?
                .l()?;
                let id_obj = id_owned.to_java(c)?;
                let closure = void_closure(move |env: &mut JNIEnv, args: &[JObject]| {
                    let mut inner =
                        JvmContext::from_env(unsafe { JNIEnv::from_raw(env.get_raw()) }?);
                    let mut guard = cb_new.lock().map_err(|_| {
                        FabricError::Internal("ResourceLoader callback lock poisoned".into())
                    })?;
                    (*guard)(&mut inner, &args[0])
                });
                let listener = create_dynamic_proxy(
                    &mut c.env,
                    "net/minecraft/server/packs/resources/ResourceManagerReloadListener",
                    closure,
                )?;
                let ident_cls = identifier_java_class(c);
                static REG_RL: OnceLock<CachedMethodId> = OnceLock::new();
                call_method_cached(
                    &REG_RL,
                    &mut c.env,
                    &loader,
                    "net/fabricmc/fabric/api/resource/v1/ResourceLoader",
                    "registerReloadListener",
                    &format!("(L{ident_cls};Lnet/minecraft/server/packs/resources/PreparableReloadListener;)V"),
                    &[JValue::Object(&id_obj), JValue::Object(&listener)],
                )?;
                Ok(())
            },
            |c| {
                static GET_RMH: OnceLock<CachedStaticMethodId> = OnceLock::new();
                let helper = call_static_method_cached(
                    &GET_RMH,
                    &mut c.env,
                    "net/fabricmc/fabric/api/resource/ResourceManagerHelper",
                    "get",
                    "(Lnet/minecraft/server/packs/PackType;)Lnet/fabricmc/fabric/api/resource/ResourceManagerHelper;",
                    &[JValue::Object(&pack_obj)],
                )?
                .l()?;
                let id_inner = id_for_old.clone();
                let listener = create_named_dynamic_proxy(
                    &mut c.env,
                    "net/fabricmc/fabric/api/resource/SimpleSynchronousResourceReloadListener",
                    move |env: &mut JNIEnv, method_name: &str, args: &[JObject]| {
                        let mut inner =
                            JvmContext::from_env(unsafe { JNIEnv::from_raw(env.get_raw()) }?);
                        if method_name == "getFabricId" {
                            return id_inner.to_java(&mut inner);
                        }
                        let mut guard = cb_old.lock().map_err(|_| {
                            FabricError::Internal("ResourceLoader callback lock poisoned".into())
                        })?;
                        (*guard)(&mut inner, &args[0])?;
                        Ok(JObject::null())
                    },
                )?;
                static REG_RMH: OnceLock<CachedMethodId> = OnceLock::new();
                call_method_cached(
                    &REG_RMH,
                    &mut c.env,
                    &helper,
                    "net/fabricmc/fabric/api/resource/ResourceManagerHelper",
                    "registerReloadListener",
                    "(Lnet/fabricmc/fabric/api/resource/IdentifiableResourceReloadListener;)V",
                    &[JValue::Object(&listener)],
                )?;
                Ok(())
            },
        )
    }
}
