//! Fabric `BlockEntityType` builder and version-adaptive `ValueInput` / `ValueOutput` serialization.

use std::sync::OnceLock;

use jni::objects::{JObject, JValue};

use crate::api::base::Identifier;
use crate::api::registry::{Block, BlockEntity, BlockEntityType, BuiltInRegistries};
use crate::api::world::{BlockPos, BlockState, ItemStack, Level};
use crate::error::FabricError;
use crate::jni_cache::{
    call_method_cached, call_static_method_cached, get_static_field_cached, CachedMethodId,
    CachedStaticFieldId, CachedStaticMethodId,
};
use crate::runtime::{JvmContext, McObject};

/// Registers a `BlockEntityType<T>` via `FabricBlockEntityTypeBuilder.create(factory, blocks...).build()`.
pub struct FabricBlockEntityTypeBuilder;

impl FabricBlockEntityTypeBuilder {
    pub fn register<'local>(
        ctx: &mut JvmContext<'local>,
        id: &Identifier,
        factory_obj: &JObject<'local>,
        blocks: &[&Block<'local>],
    ) -> Result<BlockEntityType<'local>, FabricError> {
        let block_cls = ctx.find_class("net/minecraft/world/level/block/Block")?;
        let arr = ctx
            .env
            .new_object_array(blocks.len() as i32, block_cls, JObject::null())?;
        for (i, b) in blocks.iter().enumerate() {
            ctx.env.set_object_array_element(&arr, i as i32, b.as_jobject())?;
        }
        let arr_obj: JObject = arr.into();

        static CREATE_ID: OnceLock<CachedStaticMethodId> = OnceLock::new();
        let builder = call_static_method_cached(
            &CREATE_ID,
            &mut ctx.env,
            "net/fabricmc/fabric/api/object/builder/v1/block/entity/FabricBlockEntityTypeBuilder",
            "create",
            "(Lnet/fabricmc/fabric/api/object/builder/v1/block/entity/FabricBlockEntityTypeBuilder$Factory;[Lnet/minecraft/world/level/block/Block;)Lnet/fabricmc/fabric/api/object/builder/v1/block/entity/FabricBlockEntityTypeBuilder;",
            &[JValue::Object(factory_obj), JValue::Object(&arr_obj)],
        )?
        .l()?;

        static BUILD_ID: OnceLock<CachedMethodId> = OnceLock::new();
        let be_type_obj = call_method_cached(
            &BUILD_ID,
            &mut ctx.env,
            &builder,
            "net/fabricmc/fabric/api/object/builder/v1/block/entity/FabricBlockEntityTypeBuilder",
            "build",
            "()Lnet/minecraft/world/level/block/entity/BlockEntityType;",
            &[],
        )?
        .l()?;

        let reg = BuiltInRegistries::block_entity_type(ctx)?;
        let registered = reg.register_raw(ctx, id, &be_type_obj)?;
        Ok(BlockEntityType(registered))
    }
}

/// Wrapper for MC 1.21.6+/26.3+ `net.minecraft.world.level.storage.ValueInput`.
#[repr(transparent)]
#[derive(Debug)]
pub struct ValueInput<'local>(pub JObject<'local>);

impl<'local> ValueInput<'local> {
    pub fn get_int_or(
        &self,
        ctx: &mut JvmContext<'local>,
        key: &str,
        default_val: i32,
    ) -> Result<i32, FabricError> {
        static MID: OnceLock<CachedMethodId> = OnceLock::new();
        let k = ctx.new_string(key)?;
        Ok(call_method_cached(
            &MID,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/level/storage/ValueInput",
            "getIntOr",
            "(Ljava/lang/String;I)I",
            &[JValue::Object(&k.into()), JValue::Int(default_val)],
        )?
        .i()?)
    }

    pub fn get_long_or(
        &self,
        ctx: &mut JvmContext<'local>,
        key: &str,
        default_val: i64,
    ) -> Result<i64, FabricError> {
        static MID: OnceLock<CachedMethodId> = OnceLock::new();
        let k = ctx.new_string(key)?;
        Ok(call_method_cached(
            &MID,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/level/storage/ValueInput",
            "getLongOr",
            "(Ljava/lang/String;J)J",
            &[JValue::Object(&k.into()), JValue::Long(default_val)],
        )?
        .j()?)
    }

    pub fn get_float_or(
        &self,
        ctx: &mut JvmContext<'local>,
        key: &str,
        default_val: f32,
    ) -> Result<f32, FabricError> {
        static MID: OnceLock<CachedMethodId> = OnceLock::new();
        let k = ctx.new_string(key)?;
        Ok(call_method_cached(
            &MID,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/level/storage/ValueInput",
            "getFloatOr",
            "(Ljava/lang/String;F)F",
            &[JValue::Object(&k.into()), JValue::Float(default_val)],
        )?
        .f()?)
    }

    pub fn get_boolean_or(
        &self,
        ctx: &mut JvmContext<'local>,
        key: &str,
        default_val: bool,
    ) -> Result<bool, FabricError> {
        static MID: OnceLock<CachedMethodId> = OnceLock::new();
        let k = ctx.new_string(key)?;
        Ok(call_method_cached(
            &MID,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/level/storage/ValueInput",
            "getBooleanOr",
            "(Ljava/lang/String;Z)Z",
            &[
                JValue::Object(&k.into()),
                JValue::Bool(u8::from(default_val)),
            ],
        )?
        .z()?)
    }

    pub fn get_string_or(
        &self,
        ctx: &mut JvmContext<'local>,
        key: &str,
        default_val: &str,
    ) -> Result<String, FabricError> {
        static MID: OnceLock<CachedMethodId> = OnceLock::new();
        let k = ctx.new_string(key)?;
        let d = ctx.new_string(default_val)?;
        let obj = call_method_cached(
            &MID,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/level/storage/ValueInput",
            "getStringOr",
            "(Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;",
            &[JValue::Object(&k.into()), JValue::Object(&d.into())],
        )?
        .l()?;
        ctx.get_string(&obj)
    }

    pub fn read_item_stack(
        &self,
        ctx: &mut JvmContext<'local>,
        key: &str,
    ) -> Result<ItemStack<'local>, FabricError> {
        static CODEC_FID: OnceLock<CachedStaticFieldId> = OnceLock::new();
        let codec = get_static_field_cached(
            &CODEC_FID,
            &mut ctx.env,
            "net/minecraft/world/item/ItemStack",
            "OPTIONAL_CODEC",
            "Lcom/mojang/serialization/Codec;",
        )?
        .l()?;

        static READ_MID: OnceLock<CachedMethodId> = OnceLock::new();
        let k = ctx.new_string(key)?;
        let opt = call_method_cached(
            &READ_MID,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/level/storage/ValueInput",
            "read",
            "(Ljava/lang/String;Lcom/mojang/serialization/Codec;)Ljava/util/Optional;",
            &[JValue::Object(&k.into()), JValue::Object(&codec)],
        )?
        .l()?;

        static IS_PRESENT: OnceLock<CachedMethodId> = OnceLock::new();
        let present = call_method_cached(
            &IS_PRESENT,
            &mut ctx.env,
            &opt,
            "java/util/Optional",
            "isPresent",
            "()Z",
            &[],
        )?
        .z()?;
        if !present {
            return ItemStack::empty(ctx);
        }
        static GET_OPT: OnceLock<CachedMethodId> = OnceLock::new();
        let obj = call_method_cached(
            &GET_OPT,
            &mut ctx.env,
            &opt,
            "java/util/Optional",
            "get",
            "()Ljava/lang/Object;",
            &[],
        )?
        .l()?;
        Ok(ItemStack::from_jobject(obj))
    }
}

/// Wrapper for MC 1.21.6+/26.3+ `net.minecraft.world.level.storage.ValueOutput`.
#[repr(transparent)]
#[derive(Debug)]
pub struct ValueOutput<'local>(pub JObject<'local>);

impl<'local> ValueOutput<'local> {
    pub fn put_int(
        &self,
        ctx: &mut JvmContext<'local>,
        key: &str,
        value: i32,
    ) -> Result<(), FabricError> {
        static MID: OnceLock<CachedMethodId> = OnceLock::new();
        let k = ctx.new_string(key)?;
        call_method_cached(
            &MID,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/level/storage/ValueOutput",
            "putInt",
            "(Ljava/lang/String;I)V",
            &[JValue::Object(&k.into()), JValue::Int(value)],
        )?;
        Ok(())
    }

    pub fn put_long(
        &self,
        ctx: &mut JvmContext<'local>,
        key: &str,
        value: i64,
    ) -> Result<(), FabricError> {
        static MID: OnceLock<CachedMethodId> = OnceLock::new();
        let k = ctx.new_string(key)?;
        call_method_cached(
            &MID,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/level/storage/ValueOutput",
            "putLong",
            "(Ljava/lang/String;J)V",
            &[JValue::Object(&k.into()), JValue::Long(value)],
        )?;
        Ok(())
    }

    pub fn put_float(
        &self,
        ctx: &mut JvmContext<'local>,
        key: &str,
        value: f32,
    ) -> Result<(), FabricError> {
        static MID: OnceLock<CachedMethodId> = OnceLock::new();
        let k = ctx.new_string(key)?;
        call_method_cached(
            &MID,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/level/storage/ValueOutput",
            "putFloat",
            "(Ljava/lang/String;F)V",
            &[JValue::Object(&k.into()), JValue::Float(value)],
        )?;
        Ok(())
    }

    pub fn put_boolean(
        &self,
        ctx: &mut JvmContext<'local>,
        key: &str,
        value: bool,
    ) -> Result<(), FabricError> {
        static MID: OnceLock<CachedMethodId> = OnceLock::new();
        let k = ctx.new_string(key)?;
        call_method_cached(
            &MID,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/level/storage/ValueOutput",
            "putBoolean",
            "(Ljava/lang/String;Z)V",
            &[JValue::Object(&k.into()), JValue::Bool(u8::from(value))],
        )?;
        Ok(())
    }

    pub fn put_string(
        &self,
        ctx: &mut JvmContext<'local>,
        key: &str,
        value: &str,
    ) -> Result<(), FabricError> {
        static MID: OnceLock<CachedMethodId> = OnceLock::new();
        let k = ctx.new_string(key)?;
        let v = ctx.new_string(value)?;
        call_method_cached(
            &MID,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/level/storage/ValueOutput",
            "putString",
            "(Ljava/lang/String;Ljava/lang/String;)V",
            &[JValue::Object(&k.into()), JValue::Object(&v.into())],
        )?;
        Ok(())
    }

    pub fn store_item_stack(
        &self,
        ctx: &mut JvmContext<'local>,
        key: &str,
        stack: &ItemStack<'local>,
    ) -> Result<(), FabricError> {
        if stack.is_empty(ctx)? {
            return Ok(());
        }
        static CODEC_FID: OnceLock<CachedStaticFieldId> = OnceLock::new();
        let codec = get_static_field_cached(
            &CODEC_FID,
            &mut ctx.env,
            "net/minecraft/world/item/ItemStack",
            "OPTIONAL_CODEC",
            "Lcom/mojang/serialization/Codec;",
        )?
        .l()?;

        static STORE_MID: OnceLock<CachedMethodId> = OnceLock::new();
        let k = ctx.new_string(key)?;
        call_method_cached(
            &STORE_MID,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/level/storage/ValueOutput",
            "store",
            "(Ljava/lang/String;Lcom/mojang/serialization/Codec;Ljava/lang/Object;)V",
            &[
                JValue::Object(&k.into()),
                JValue::Object(&codec),
                JValue::Object(stack.as_jobject()),
            ],
        )?;
        Ok(())
    }
}

/// Sync and lifecycle helpers for `BlockEntity` subclasses.
pub struct BlockEntityHelpers;

impl BlockEntityHelpers {
    pub fn create_update_packet<'local>(
        ctx: &mut JvmContext<'local>,
        be: &JObject<'local>,
    ) -> Result<JObject<'local>, FabricError> {
        static CREATE_PKT: OnceLock<CachedStaticMethodId> = OnceLock::new();
        Ok(call_static_method_cached(
            &CREATE_PKT,
            &mut ctx.env,
            "net/minecraft/network/protocol/game/ClientboundBlockEntityDataPacket",
            "create",
            "(Lnet/minecraft/world/level/block/entity/BlockEntity;)Lnet/minecraft/network/protocol/game/ClientboundBlockEntityDataPacket;",
            &[JValue::Object(be)],
        )?
        .l()?)
    }

    pub fn save_without_metadata<'local>(
        ctx: &mut JvmContext<'local>,
        be: &JObject<'local>,
        registries: &JObject<'local>,
    ) -> Result<JObject<'local>, FabricError> {
        static SAVE_TAG: OnceLock<CachedMethodId> = OnceLock::new();
        Ok(call_method_cached(
            &SAVE_TAG,
            &mut ctx.env,
            be,
            "net/minecraft/world/level/block/entity/BlockEntity",
            "saveWithoutMetadata",
            "(Lnet/minecraft/core/HolderLookup$Provider;)Lnet/minecraft/nbt/CompoundTag;",
            &[JValue::Object(registries)],
        )?
        .l()?)
    }

    pub fn set_changed<'a>(
        ctx: &mut JvmContext<'a>,
        be: &JObject<'a>,
    ) -> Result<(), FabricError> {
        static SET_CHANGED: OnceLock<CachedMethodId> = OnceLock::new();
        call_method_cached(
            &SET_CHANGED,
            &mut ctx.env,
            be,
            "net/minecraft/world/level/block/entity/BlockEntity",
            "setChanged",
            "()V",
            &[],
        )?;
        Ok(())
    }

    pub fn get_block_pos<'local>(
        ctx: &mut JvmContext<'local>,
        be: &JObject<'local>,
    ) -> Result<BlockPos<'local>, FabricError> {
        static GET_POS: OnceLock<CachedMethodId> = OnceLock::new();
        Ok(BlockPos::from_jobject(
            call_method_cached(
                &GET_POS,
                &mut ctx.env,
                be,
                "net/minecraft/world/level/block/entity/BlockEntity",
                "getBlockPos",
                "()Lnet/minecraft/core/BlockPos;",
                &[],
            )?
            .l()?,
        ))
    }

    pub fn get_block_state<'local>(
        ctx: &mut JvmContext<'local>,
        be: &JObject<'local>,
    ) -> Result<BlockState<'local>, FabricError> {
        static GET_BS: OnceLock<CachedMethodId> = OnceLock::new();
        Ok(BlockState::from_jobject(
            call_method_cached(
                &GET_BS,
                &mut ctx.env,
                be,
                "net/minecraft/world/level/block/entity/BlockEntity",
                "getBlockState",
                "()Lnet/minecraft/world/level/block/state/BlockState;",
                &[],
            )?
            .l()?,
        ))
    }

    pub fn get_level<'local>(
        ctx: &mut JvmContext<'local>,
        be: &JObject<'local>,
    ) -> Result<Option<Level<'local>>, FabricError> {
        static GET_LVL: OnceLock<CachedMethodId> = OnceLock::new();
        let obj = call_method_cached(
            &GET_LVL,
            &mut ctx.env,
            be,
            "net/minecraft/world/level/block/entity/BlockEntity",
            "getLevel",
            "()Lnet/minecraft/world/level/Level;",
            &[],
        )?
        .l()?;
        if obj.is_null() {
            Ok(None)
        } else {
            Ok(Some(Level::from_jobject(obj)))
        }
    }

    /// Calls `setChanged()` and notifies clients (`sendBlockUpdated`).
    pub fn notify_update<'a>(
        ctx: &mut JvmContext<'a>,
        be: &JObject<'a>,
    ) -> Result<(), FabricError> {
        Self::set_changed(ctx, be)?;
        if let Some(level) = Self::get_level(ctx, be)? {
            let pos = Self::get_block_pos(ctx, be)?;
            let state = Self::get_block_state(ctx, be)?;
            level.send_block_updated(ctx, &pos, &state, &state, 3)?;
        }
        Ok(())
    }

    pub fn as_block_entity<'local>(be: JObject<'local>) -> BlockEntity<'local> {
        BlockEntity::from_jobject(be)
    }
}
