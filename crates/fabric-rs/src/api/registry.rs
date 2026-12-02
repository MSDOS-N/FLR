//! Minecraft registries (`BuiltInRegistries`, `Registry`), `Block`, `Item`, `BlockItem`,
//! `BlockEntity`, `SoundEvent`, and builder properties.

use std::sync::OnceLock;

use jni::objects::{JObject, JValue};

use crate::api::base::{identifier_java_class, Identifier, ResourceKey};
use crate::error::FabricError;
use crate::jni_cache::{
    call_method_cached, call_static_method_cached, get_field_cached, get_static_field_cached,
    new_object_cached, CachedFieldId, CachedMethodId, CachedStaticFieldId, CachedStaticMethodId,
};
use crate::runtime::{JvmContext, McObject};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rarity {
    Common,
    Uncommon,
    Rare,
    Epic,
}

impl Rarity {
    pub fn to_java<'local>(
        self,
        ctx: &mut JvmContext<'local>,
    ) -> Result<JObject<'local>, FabricError> {
        let field = match self {
            Rarity::Common => "COMMON",
            Rarity::Uncommon => "UNCOMMON",
            Rarity::Rare => "RARE",
            Rarity::Epic => "EPIC",
        };
        let cls = ctx.find_class("net/minecraft/world/item/Rarity")?;
        let mapped_field = crate::mappings::remap_field(
            &mut ctx.env,
            "net/minecraft/world/item/Rarity",
            field,
            "Lnet/minecraft/world/item/Rarity;",
        );
        let mapped_desc =
            crate::mappings::remap_descriptor(&mut ctx.env, "Lnet/minecraft/world/item/Rarity;");
        let val = ctx.env.get_static_field(cls, &*mapped_field, &mapped_desc)?;
        Ok(val.l()?)
    }
}

/// Provides access to Minecraft `BuiltInRegistries` and `Registries` keys across versions.
pub struct BuiltInRegistries;

impl BuiltInRegistries {
    fn get_registry<'local>(
        ctx: &mut JvmContext<'local>,
        field: &str,
        desc: &str,
    ) -> Result<Registry<'local>, FabricError> {
        let cls = ctx.find_class("net/minecraft/core/registries/BuiltInRegistries")?;
        let mapped_desc = crate::mappings::remap_descriptor(&mut ctx.env, desc);
        let mapped_field = crate::mappings::remap_field(
            &mut ctx.env,
            "net/minecraft/core/registries/BuiltInRegistries",
            field,
            desc,
        );
        let val = ctx.env.get_static_field(cls, &*mapped_field, &mapped_desc)?;
        Ok(Registry(val.l()?))
    }

    pub fn item<'local>(ctx: &mut JvmContext<'local>) -> Result<Registry<'local>, FabricError> {
        Self::get_registry(ctx, "ITEM", "Lnet/minecraft/core/DefaultedRegistry;")
    }

    pub fn block<'local>(ctx: &mut JvmContext<'local>) -> Result<Registry<'local>, FabricError> {
        Self::get_registry(ctx, "BLOCK", "Lnet/minecraft/core/DefaultedRegistry;")
    }

    pub fn block_entity_type<'local>(
        ctx: &mut JvmContext<'local>,
    ) -> Result<Registry<'local>, FabricError> {
        Self::get_registry(ctx, "BLOCK_ENTITY_TYPE", "Lnet/minecraft/core/Registry;")
    }

    pub fn entity_type<'local>(
        ctx: &mut JvmContext<'local>,
    ) -> Result<Registry<'local>, FabricError> {
        Self::get_registry(ctx, "ENTITY_TYPE", "Lnet/minecraft/core/DefaultedRegistry;")
    }

    pub fn fluid<'local>(ctx: &mut JvmContext<'local>) -> Result<Registry<'local>, FabricError> {
        Self::get_registry(ctx, "FLUID", "Lnet/minecraft/core/DefaultedRegistry;")
    }

    pub fn sound_event<'local>(
        ctx: &mut JvmContext<'local>,
    ) -> Result<Registry<'local>, FabricError> {
        Self::get_registry(ctx, "SOUND_EVENT", "Lnet/minecraft/core/Registry;")
    }

    pub fn particle_type<'local>(
        ctx: &mut JvmContext<'local>,
    ) -> Result<Registry<'local>, FabricError> {
        Self::get_registry(ctx, "PARTICLE_TYPE", "Lnet/minecraft/core/Registry;")
    }

    pub fn menu<'local>(ctx: &mut JvmContext<'local>) -> Result<Registry<'local>, FabricError> {
        Self::get_registry(ctx, "MENU", "Lnet/minecraft/core/Registry;")
    }

    pub fn creative_mode_tab<'local>(
        ctx: &mut JvmContext<'local>,
    ) -> Result<Registry<'local>, FabricError> {
        Self::get_registry(ctx, "CREATIVE_MODE_TAB", "Lnet/minecraft/core/Registry;")
    }

    pub fn recipe_type<'local>(
        ctx: &mut JvmContext<'local>,
    ) -> Result<Registry<'local>, FabricError> {
        Self::get_registry(ctx, "RECIPE_TYPE", "Lnet/minecraft/core/Registry;")
    }

    pub fn recipe_serializer<'local>(
        ctx: &mut JvmContext<'local>,
    ) -> Result<Registry<'local>, FabricError> {
        Self::get_registry(ctx, "RECIPE_SERIALIZER", "Lnet/minecraft/core/Registry;")
    }

    pub fn mob_effect<'local>(
        ctx: &mut JvmContext<'local>,
    ) -> Result<Registry<'local>, FabricError> {
        Self::get_registry(ctx, "MOB_EFFECT", "Lnet/minecraft/core/Registry;")
    }

    pub fn potion<'local>(ctx: &mut JvmContext<'local>) -> Result<Registry<'local>, FabricError> {
        Self::get_registry(ctx, "POTION", "Lnet/minecraft/core/DefaultedRegistry;")
    }

    /// Returns `BuiltInRegistries.ENCHANTMENT` on MC `1.20.x`; returns [`FabricError::UnsupportedVersion`]
    /// on MC `1.21+` / `26.x+` where enchantments moved to data-driven registries.
    pub fn enchantment<'local>(
        ctx: &mut JvmContext<'local>,
    ) -> Result<Registry<'local>, FabricError> {
        Self::get_registry(ctx, "ENCHANTMENT", "Lnet/minecraft/core/Registry;").map_err(|_| {
            FabricError::UnsupportedVersion(
                "BuiltInRegistries.ENCHANTMENT moved to data-driven Registries.ENCHANTMENT in MC 1.21+".to_string(),
            )
        })
    }

    pub fn data_component_type<'local>(
        ctx: &mut JvmContext<'local>,
    ) -> Result<Registry<'local>, FabricError> {
        Self::get_registry(ctx, "DATA_COMPONENT_TYPE", "Lnet/minecraft/core/Registry;")
    }

    pub fn key<'local>(
        ctx: &mut JvmContext<'local>,
        field: &str,
    ) -> Result<ResourceKey<'local>, FabricError> {
        let cls = ctx.find_class("net/minecraft/core/registries/Registries")?;
        let mapped_field = crate::mappings::remap_field(
            &mut ctx.env,
            "net/minecraft/core/registries/Registries",
            field,
            "Lnet/minecraft/resources/ResourceKey;",
        );
        let mapped_desc = crate::mappings::remap_descriptor(
            &mut ctx.env,
            "Lnet/minecraft/resources/ResourceKey;",
        );
        let val = ctx.env.get_static_field(cls, &*mapped_field, &mapped_desc)?;
        Ok(ResourceKey::from_jobject(val.l()?))
    }
}

/// Wrapper for `net.minecraft.core.Registry<T>`.
#[repr(transparent)]
#[derive(Debug)]
pub struct Registry<'local>(JObject<'local>);

impl<'local> Registry<'local> {
    pub fn register_raw(
        &self,
        ctx: &mut JvmContext<'local>,
        id: &Identifier,
        value: &JObject<'local>,
    ) -> Result<JObject<'local>, FabricError> {
        let ident_cls = identifier_java_class(ctx);
        let id_obj = id.to_java(ctx)?;
        let desc = format!(
            "(Lnet/minecraft/core/Registry;L{ident_cls};Ljava/lang/Object;)Ljava/lang/Object;"
        );
        static REG_ID: OnceLock<CachedStaticMethodId> = OnceLock::new();
        let val = call_static_method_cached(
            &REG_ID,
            &mut ctx.env,
            "net/minecraft/core/Registry",
            "register",
            &desc,
            &[
                JValue::Object(&self.0),
                JValue::Object(&id_obj),
                JValue::Object(value),
            ],
        )?;
        Ok(val.l()?)
    }

    pub fn get_value(
        &self,
        ctx: &mut JvmContext<'local>,
        id: &Identifier,
    ) -> Result<JObject<'local>, FabricError> {
        let ident_cls = identifier_java_class(ctx);
        let id_obj = id.to_java(ctx)?;
        let desc = format!("(L{ident_cls};)Ljava/lang/Object;");
        // MC 1.21.2+/26.3 uses `getValue(Identifier)`, <= 1.21.1 used `get(ResourceLocation)`
        static GET_VALUE_ID: OnceLock<CachedMethodId> = OnceLock::new();
        static GET_LEGACY_ID: OnceLock<CachedMethodId> = OnceLock::new();
        static USE_GET_VALUE: OnceLock<bool> = OnceLock::new();
        let has_get_value = crate::jni_cache::has_method_cached(
            &USE_GET_VALUE,
            &mut ctx.env,
            "net/minecraft/core/Registry",
            "getValue",
            &desc,
        );
        if has_get_value {
            let v = call_method_cached(
                &GET_VALUE_ID,
                &mut ctx.env,
                &self.0,
                "net/minecraft/core/Registry",
                "getValue",
                &desc,
                &[JValue::Object(&id_obj)],
            )?;
            Ok(v.l()?)
        } else {
            let v = call_method_cached(
                &GET_LEGACY_ID,
                &mut ctx.env,
                &self.0,
                "net/minecraft/core/Registry",
                "get",
                &desc,
                &[JValue::Object(&id_obj)],
            )?;
            Ok(v.l()?)
        }
    }

    /// Wraps a direct registry entry in a `net.minecraft.core.Holder<T>`.
    pub fn wrap_as_holder(
        &self,
        ctx: &mut JvmContext<'local>,
        value: &JObject<'local>,
    ) -> Result<JObject<'local>, FabricError> {
        static WRAP_ID: OnceLock<CachedMethodId> = OnceLock::new();
        Ok(call_method_cached(
            &WRAP_ID,
            &mut ctx.env,
            &self.0,
            "net/minecraft/core/Registry",
            "wrapAsHolder",
            "(Ljava/lang/Object;)Lnet/minecraft/core/Holder;",
            &[JValue::Object(value)],
        )?
        .l()?)
    }

    pub fn get_item(
        ctx: &mut JvmContext<'local>,
        id: &Identifier,
    ) -> Result<Item<'local>, FabricError> {
        let reg = BuiltInRegistries::item(ctx)?;
        Ok(Item(reg.get_value(ctx, id)?))
    }

    pub fn get_block(
        ctx: &mut JvmContext<'local>,
        id: &Identifier,
    ) -> Result<Block<'local>, FabricError> {
        let reg = BuiltInRegistries::block(ctx)?;
        Ok(Block(reg.get_value(ctx, id)?))
    }

    pub fn register_item(
        ctx: &mut JvmContext<'local>,
        id: &Identifier,
        props: ItemProperties,
    ) -> Result<Item<'local>, FabricError> {
        let java_props = props.build_for_id(ctx, id)?;
        static ITEM_CTOR: OnceLock<CachedMethodId> = OnceLock::new();
        let item_obj = new_object_cached(
            &ITEM_CTOR,
            &mut ctx.env,
            "net/minecraft/world/item/Item",
            "(Lnet/minecraft/world/item/Item$Properties;)V",
            &[JValue::Object(&java_props)],
        )?;
        let reg = BuiltInRegistries::item(ctx)?;
        let registered = reg.register_raw(ctx, id, &item_obj)?;
        Ok(Item(registered))
    }

    pub fn register_custom_item(
        ctx: &mut JvmContext<'local>,
        id: &Identifier,
        custom_java_class: &str,
        props: ItemProperties,
    ) -> Result<Item<'local>, FabricError> {
        let java_props = props.build_for_id(ctx, id)?;
        let cls = ctx.find_class(custom_java_class)?;
        let ctor_desc = crate::mappings::remap_descriptor(
            &mut ctx.env,
            "(Lnet/minecraft/world/item/Item$Properties;)V",
        );
        let obj = ctx
            .env
            .new_object(cls, &ctor_desc, &[JValue::Object(&java_props)])?;
        let reg = BuiltInRegistries::item(ctx)?;
        let registered = reg.register_raw(ctx, id, &obj)?;
        Ok(Item(registered))
    }

    pub fn register_block(
        ctx: &mut JvmContext<'local>,
        id: &Identifier,
        props: BlockProperties,
    ) -> Result<Block<'local>, FabricError> {
        let java_props = props.build_for_id(ctx, id)?;
        static BLOCK_CTOR: OnceLock<CachedMethodId> = OnceLock::new();
        let block_obj = new_object_cached(
            &BLOCK_CTOR,
            &mut ctx.env,
            "net/minecraft/world/level/block/Block",
            "(Lnet/minecraft/world/level/block/state/BlockBehaviour$Properties;)V",
            &[JValue::Object(&java_props)],
        )?;
        let reg = BuiltInRegistries::block(ctx)?;
        let registered = reg.register_raw(ctx, id, &block_obj)?;
        Ok(Block(registered))
    }

    pub fn register_custom_block(
        ctx: &mut JvmContext<'local>,
        id: &Identifier,
        custom_java_class: &str,
        props: BlockProperties,
    ) -> Result<Block<'local>, FabricError> {
        let java_props = props.build_for_id(ctx, id)?;
        let cls = ctx.find_class(custom_java_class)?;
        let ctor_desc = crate::mappings::remap_descriptor(
            &mut ctx.env,
            "(Lnet/minecraft/world/level/block/state/BlockBehaviour$Properties;)V",
        );
        let obj = ctx
            .env
            .new_object(cls, &ctor_desc, &[JValue::Object(&java_props)])?;
        let reg = BuiltInRegistries::block(ctx)?;
        let registered = reg.register_raw(ctx, id, &obj)?;
        Ok(Block(registered))
    }

    pub fn register_block_with_item(
        ctx: &mut JvmContext<'local>,
        id: &Identifier,
        block_props: BlockProperties,
        item_props: ItemProperties,
    ) -> Result<(Block<'local>, BlockItem<'local>), FabricError> {
        let block = Self::register_block(ctx, id, block_props)?;
        let item = Self::register_block_item(ctx, id, &block, item_props)?;
        Ok((block, item))
    }

    pub fn register_custom_block_with_item(
        ctx: &mut JvmContext<'local>,
        id: &Identifier,
        custom_java_class: &str,
        block_props: BlockProperties,
        item_props: ItemProperties,
    ) -> Result<(Block<'local>, BlockItem<'local>), FabricError> {
        let block = Self::register_custom_block(ctx, id, custom_java_class, block_props)?;
        let item = Self::register_block_item(ctx, id, &block, item_props)?;
        Ok((block, item))
    }

    pub fn register_block_item(
        ctx: &mut JvmContext<'local>,
        id: &Identifier,
        block: &Block<'local>,
        item_props: ItemProperties,
    ) -> Result<BlockItem<'local>, FabricError> {
        let java_item_props = item_props.use_block_description_prefix().build_for_id(ctx, id)?;
        static BI_CTOR: OnceLock<CachedMethodId> = OnceLock::new();
        let block_item = new_object_cached(
            &BI_CTOR,
            &mut ctx.env,
            "net/minecraft/world/item/BlockItem",
            "(Lnet/minecraft/world/level/block/Block;Lnet/minecraft/world/item/Item$Properties;)V",
            &[
                JValue::Object(block.as_jobject()),
                JValue::Object(&java_item_props),
            ],
        )?;
        let reg = BuiltInRegistries::item(ctx)?;
        let registered = reg.register_raw(ctx, id, &block_item)?;
        Ok(BlockItem(registered))
    }

    pub fn register_block_instance(
        ctx: &mut JvmContext<'local>,
        id: &Identifier,
        block_obj: &JObject<'local>,
    ) -> Result<Block<'local>, FabricError> {
        let reg = BuiltInRegistries::block(ctx)?;
        let registered = reg.register_raw(ctx, id, block_obj)?;
        Ok(Block(registered))
    }

    pub fn register_block_instance_with_item(
        ctx: &mut JvmContext<'local>,
        id: &Identifier,
        block_obj: &JObject<'local>,
        item_props: ItemProperties,
    ) -> Result<(Block<'local>, BlockItem<'local>), FabricError> {
        let block = Self::register_block_instance(ctx, id, block_obj)?;
        let item = Self::register_block_item(ctx, id, &block, item_props)?;
        Ok((block, item))
    }

    pub fn register_block_item_instance(
        ctx: &mut JvmContext<'local>,
        id: &Identifier,
        item_obj: &JObject<'local>,
    ) -> Result<BlockItem<'local>, FabricError> {
        let reg = BuiltInRegistries::item(ctx)?;
        let registered = reg.register_raw(ctx, id, item_obj)?;
        Ok(BlockItem(registered))
    }

    pub fn register_sound_event(
        ctx: &mut JvmContext<'local>,
        id: &Identifier,
    ) -> Result<SoundEvent<'local>, FabricError> {
        let ident_cls = identifier_java_class(ctx);
        let id_obj = id.to_java(ctx)?;
        static CREATE_SE: OnceLock<CachedStaticMethodId> = OnceLock::new();
        let se_obj = call_static_method_cached(
            &CREATE_SE,
            &mut ctx.env,
            "net/minecraft/sounds/SoundEvent",
            "createVariableRangeEvent",
            &format!("(L{ident_cls};)Lnet/minecraft/sounds/SoundEvent;"),
            &[JValue::Object(&id_obj)],
        )?
        .l()?;
        let reg = BuiltInRegistries::sound_event(ctx)?;
        let registered = reg.register_raw(ctx, id, &se_obj)?;
        Ok(SoundEvent(registered))
    }

    pub fn get_block_key(
        &self,
        ctx: &mut JvmContext<'local>,
        value: &JObject<'local>,
    ) -> Result<Identifier, FabricError> {
        static GET_KEY: OnceLock<CachedMethodId> = OnceLock::new();
        let ident_cls = identifier_java_class(ctx);
        let id_obj = call_method_cached(
            &GET_KEY,
            &mut ctx.env,
            &self.0,
            "net/minecraft/core/Registry",
            "getKey",
            &format!("(Ljava/lang/Object;)L{ident_cls};"),
            &[JValue::Object(value)],
        )?
        .l()?;
        Identifier::from_java(ctx, &id_obj)
    }
}

impl<'local> AsRef<JObject<'local>> for Registry<'local> {
    fn as_ref(&self) -> &JObject<'local> {
        &self.0
    }
}

impl<'local> McObject<'local> for Registry<'local> {
    const JAVA_CLASS: &'static str = "net/minecraft/core/Registry";
    fn from_jobject(obj: JObject<'local>) -> Self {
        Self(obj)
    }
}

/// Builder for `net.minecraft.world.item.Item$Properties`, automatically setting `ResourceKey<Item>` on MC >= 1.21.2.
#[derive(Debug, Clone)]
#[derive(Default)]
pub struct ItemProperties {
    pub max_stack_size: Option<i32>,
    pub max_damage: Option<i32>,
    pub fire_resistant: bool,
    pub rarity: Option<Rarity>,
    pub block_desc_prefix: bool,
}


impl ItemProperties {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn stacks_to(mut self, count: i32) -> Self {
        self.max_stack_size = Some(count);
        self
    }

    pub fn durability(mut self, damage: i32) -> Self {
        self.max_damage = Some(damage);
        self
    }

    pub fn fire_resistant(mut self) -> Self {
        self.fire_resistant = true;
        self
    }

    pub fn rarity(mut self, r: Rarity) -> Self {
        self.rarity = Some(r);
        self
    }

    pub fn use_block_description_prefix(mut self) -> Self {
        self.block_desc_prefix = true;
        self
    }

    pub fn build_for_id<'local>(
        &self,
        ctx: &mut JvmContext<'local>,
        id: &Identifier,
    ) -> Result<JObject<'local>, FabricError> {
        const CLS: &str = "net/minecraft/world/item/Item$Properties";
        const FABRIC_SETTINGS_CLS: &str = "net/fabricmc/fabric/api/item/v1/FabricItemSettings";

        // MC 1.21.2+ / 26.3+ requires Item$Properties.setId(ResourceKey<Item>).
        // On older Fabric (<= 1.20.4), `FabricItemSettings extends Item$Properties` is available
        // as an unobfuscated subclass and works interchangeably with vanilla `Item$Properties`.
        static SET_ID_METHOD: OnceLock<Option<CachedMethodId>> = OnceLock::new();
        let set_id_opt = CachedMethodId::try_get_or_resolve(
            &SET_ID_METHOD,
            &mut ctx.env,
            CLS,
            "setId",
            "(Lnet/minecraft/resources/ResourceKey;)Lnet/minecraft/world/item/Item$Properties;",
        );

        static HAS_FABRIC_ITEM_SETTINGS: OnceLock<bool> = OnceLock::new();
        static FABRIC_CTOR_ID: OnceLock<CachedMethodId> = OnceLock::new();
        static CTOR_ID: OnceLock<CachedMethodId> = OnceLock::new();
        let use_fabric_settings = set_id_opt.is_none()
            && *HAS_FABRIC_ITEM_SETTINGS.get_or_init(|| ctx.has_class(FABRIC_SETTINGS_CLS));
        let mut props = if use_fabric_settings {
            new_object_cached(&FABRIC_CTOR_ID, &mut ctx.env, FABRIC_SETTINGS_CLS, "()V", &[])?
        } else {
            new_object_cached(&CTOR_ID, &mut ctx.env, CLS, "()V", &[])?
        };

        if let Some(mid) = set_id_opt {
            let item_reg_key = BuiltInRegistries::key(ctx, "ITEM")?;
            let item_key = ResourceKey::create(ctx, &item_reg_key, id)?;
            let raw = unsafe {
                ctx.env.call_method_unchecked(
                    &props,
                    mid.as_jmethod_id(),
                    jni::signature::ReturnType::Object,
                    &[JValue::Object(item_key.as_jobject()).as_jni()],
                )
            }?;
            props = raw.l()?;
        }

        if let Some(cnt) = self.max_stack_size {
            static STACKS_TO: OnceLock<CachedMethodId> = OnceLock::new();
            props = call_method_cached(
                &STACKS_TO,
                &mut ctx.env,
                &props,
                CLS,
                "stacksTo",
                &format!("(I)L{CLS};"),
                &[JValue::Int(cnt)],
            )?
            .l()?;
        }
        if let Some(dmg) = self.max_damage {
            static DURABILITY: OnceLock<CachedMethodId> = OnceLock::new();
            props = call_method_cached(
                &DURABILITY,
                &mut ctx.env,
                &props,
                CLS,
                "durability",
                &format!("(I)L{CLS};"),
                &[JValue::Int(dmg)],
            )?
            .l()?;
        }
        if self.fire_resistant {
            static FIRE_RES: OnceLock<CachedMethodId> = OnceLock::new();
            props = call_method_cached(
                &FIRE_RES,
                &mut ctx.env,
                &props,
                CLS,
                "fireResistant",
                &format!("()L{CLS};"),
                &[],
            )?
            .l()?;
        }
        if let Some(r) = self.rarity {
            static RARITY_ID: OnceLock<CachedMethodId> = OnceLock::new();
            let r_obj = r.to_java(ctx)?;
            props = call_method_cached(
                &RARITY_ID,
                &mut ctx.env,
                &props,
                CLS,
                "rarity",
                &format!("(Lnet/minecraft/world/item/Rarity;)L{CLS};"),
                &[JValue::Object(&r_obj)],
            )?
            .l()?;
        }
        if self.block_desc_prefix {
            static BLOCK_PREFIX: OnceLock<Option<CachedMethodId>> = OnceLock::new();
            let bp_sig = format!("()L{CLS};");
            if let Some(mid) = CachedMethodId::try_get_or_resolve(
                &BLOCK_PREFIX,
                &mut ctx.env,
                CLS,
                "useBlockDescriptionPrefix",
                &bp_sig,
            ) {
                let raw = unsafe {
                    ctx.env.call_method_unchecked(
                        &props,
                        mid.as_jmethod_id(),
                        jni::signature::ReturnType::Object,
                        &[],
                    )
                }?;
                props = raw.l()?;
            }
        }

        Ok(props)
    }
}

/// Builder for `net.minecraft.world.level.block.state.BlockBehaviour$Properties`.
#[derive(Debug, Clone)]
#[derive(Default)]
pub struct BlockProperties {
    pub destroy_time: Option<f32>,
    pub explosion_resistance: Option<f32>,
    pub requires_tool: bool,
    pub no_occlusion: bool,
    pub force_solid_off: bool,
    pub sound_type: Option<&'static str>,
    pub map_color: Option<&'static str>,
}


impl BlockProperties {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn strength(mut self, destroy: f32, resistance: f32) -> Self {
        self.destroy_time = Some(destroy);
        self.explosion_resistance = Some(resistance);
        self
    }

    pub fn requires_correct_tool(mut self) -> Self {
        self.requires_tool = true;
        self
    }

    pub fn no_occlusion(mut self) -> Self {
        self.no_occlusion = true;
        self
    }

    pub fn force_solid_off(mut self) -> Self {
        self.force_solid_off = true;
        self
    }

    pub fn sound(mut self, sound_field: &'static str) -> Self {
        self.sound_type = Some(sound_field);
        self
    }

    pub fn map_color(mut self, map_color_field: &'static str) -> Self {
        self.map_color = Some(map_color_field);
        self
    }

    pub fn build_for_id<'local>(
        &self,
        ctx: &mut JvmContext<'local>,
        id: &Identifier,
    ) -> Result<JObject<'local>, FabricError> {
        const CLS: &str = "net/minecraft/world/level/block/state/BlockBehaviour$Properties";
        static OF_ID: OnceLock<CachedStaticMethodId> = OnceLock::new();
        let mut props = call_static_method_cached(
            &OF_ID,
            &mut ctx.env,
            CLS,
            "of",
            &format!("()L{CLS};"),
            &[],
        )?
        .l()?;

        // MC 1.21.2+ / 26.3+ requires BlockBehaviour$Properties.setId(ResourceKey<Block>)
        static SET_ID_METHOD: OnceLock<Option<CachedMethodId>> = OnceLock::new();
        let set_id_opt = CachedMethodId::try_get_or_resolve(
            &SET_ID_METHOD,
            &mut ctx.env,
            CLS,
            "setId",
            "(Lnet/minecraft/resources/ResourceKey;)Lnet/minecraft/world/level/block/state/BlockBehaviour$Properties;",
        );

        if let Some(mid) = set_id_opt {
            let block_reg_key = BuiltInRegistries::key(ctx, "BLOCK")?;
            let block_key = ResourceKey::create(ctx, &block_reg_key, id)?;
            let raw = unsafe {
                ctx.env.call_method_unchecked(
                    &props,
                    mid.as_jmethod_id(),
                    jni::signature::ReturnType::Object,
                    &[JValue::Object(block_key.as_jobject()).as_jni()],
                )
            }?;
            props = raw.l()?;
        }

        if let (Some(d), Some(r)) = (self.destroy_time, self.explosion_resistance) {
            static STRENGTH_ID: OnceLock<CachedMethodId> = OnceLock::new();
            props = call_method_cached(
                &STRENGTH_ID,
                &mut ctx.env,
                &props,
                CLS,
                "strength",
                &format!("(FF)L{CLS};"),
                &[JValue::Float(d), JValue::Float(r)],
            )?
            .l()?;
        }
        if self.requires_tool {
            static REQ_ID: OnceLock<CachedMethodId> = OnceLock::new();
            props = call_method_cached(
                &REQ_ID,
                &mut ctx.env,
                &props,
                CLS,
                "requiresCorrectToolForDrops",
                &format!("()L{CLS};"),
                &[],
            )?
            .l()?;
        }
        if self.no_occlusion {
            static NO_OCC: OnceLock<CachedMethodId> = OnceLock::new();
            props = call_method_cached(
                &NO_OCC,
                &mut ctx.env,
                &props,
                CLS,
                "noOcclusion",
                &format!("()L{CLS};"),
                &[],
            )?
            .l()?;
        }
        if self.force_solid_off {
            static FORCE_OFF: OnceLock<CachedMethodId> = OnceLock::new();
            props = call_method_cached(
                &FORCE_OFF,
                &mut ctx.env,
                &props,
                CLS,
                "forceSolidOff",
                &format!("()L{CLS};"),
                &[],
            )?
            .l()?;
        }
        if let Some(sound_field) = self.sound_type {
            let snd_cls = ctx.find_class("net/minecraft/world/level/block/SoundType")?;
            let mapped_field = crate::mappings::remap_field(
                &mut ctx.env,
                "net/minecraft/world/level/block/SoundType",
                sound_field,
                "Lnet/minecraft/world/level/block/SoundType;",
            );
            let mapped_desc = crate::mappings::remap_descriptor(
                &mut ctx.env,
                "Lnet/minecraft/world/level/block/SoundType;",
            );
            let snd_val = ctx.env.get_static_field(snd_cls, &*mapped_field, &mapped_desc)?.l()?;
            static SOUND_MID: OnceLock<CachedMethodId> = OnceLock::new();
            props = call_method_cached(
                &SOUND_MID,
                &mut ctx.env,
                &props,
                CLS,
                "sound",
                &format!("(Lnet/minecraft/world/level/block/SoundType;)L{CLS};"),
                &[JValue::Object(&snd_val)],
            )?
            .l()?;
        }
        if let Some(mc_field) = self.map_color {
            let mc_cls = ctx.find_class("net/minecraft/world/level/material/MapColor")?;
            let mapped_field = crate::mappings::remap_field(
                &mut ctx.env,
                "net/minecraft/world/level/material/MapColor",
                mc_field,
                "Lnet/minecraft/world/level/material/MapColor;",
            );
            let mapped_desc = crate::mappings::remap_descriptor(
                &mut ctx.env,
                "Lnet/minecraft/world/level/material/MapColor;",
            );
            let mc_val = ctx.env.get_static_field(mc_cls, &*mapped_field, &mapped_desc)?.l()?;
            static MC_MID: OnceLock<CachedMethodId> = OnceLock::new();
            props = call_method_cached(
                &MC_MID,
                &mut ctx.env,
                &props,
                CLS,
                "mapColor",
                &format!("(Lnet/minecraft/world/level/material/MapColor;)L{CLS};"),
                &[JValue::Object(&mc_val)],
            )?
            .l()?;
        }

        Ok(props)
    }
}

#[repr(transparent)]
#[derive(Debug)]
pub struct Item<'local>(pub(crate) JObject<'local>);

impl<'local> Item<'local> {
    pub fn as_item_like(&self) -> &JObject<'local> {
        &self.0
    }
}

impl<'local> AsRef<JObject<'local>> for Item<'local> {
    fn as_ref(&self) -> &JObject<'local> {
        &self.0
    }
}

impl<'local> McObject<'local> for Item<'local> {
    const JAVA_CLASS: &'static str = "net/minecraft/world/item/Item";
    fn from_jobject(obj: JObject<'local>) -> Self {
        Self(obj)
    }
}

#[repr(transparent)]
#[derive(Debug)]
pub struct BlockItem<'local>(pub(crate) JObject<'local>);

impl<'local> BlockItem<'local> {
    pub fn as_item(&self) -> Item<'local> {
        Item(unsafe { JObject::from_raw(self.0.as_raw()) })
    }

    /// Borrow this `BlockItem` as an `Item` reference without transferring JNI ownership.
    pub fn borrow_as_item(&self) -> crate::runtime::Borrowed<'_, 'local, Item<'local>> {
        crate::runtime::Borrowed::new(&self.0)
    }
}

impl<'local> AsRef<JObject<'local>> for BlockItem<'local> {
    fn as_ref(&self) -> &JObject<'local> {
        &self.0
    }
}

impl<'local> McObject<'local> for BlockItem<'local> {
    const JAVA_CLASS: &'static str = "net/minecraft/world/item/BlockItem";
    fn from_jobject(obj: JObject<'local>) -> Self {
        Self(obj)
    }
}

#[repr(transparent)]
#[derive(Debug)]
pub struct Block<'local>(pub(crate) JObject<'local>);

impl<'local> Block<'local> {
    pub fn default_block_state(
        &self,
        ctx: &mut JvmContext<'local>,
    ) -> Result<crate::api::world::BlockState<'local>, FabricError> {
        static DEF_STATE: OnceLock<CachedMethodId> = OnceLock::new();
        let val = call_method_cached(
            &DEF_STATE,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/level/block/Block",
            "defaultBlockState",
            "()Lnet/minecraft/world/level/block/state/BlockState;",
            &[],
        )?;
        Ok(crate::api::world::BlockState::from_jobject(val.l()?))
    }

    pub fn as_item(&self, ctx: &mut JvmContext<'local>) -> Result<Item<'local>, FabricError> {
        static AS_ITEM: OnceLock<CachedMethodId> = OnceLock::new();
        let val = call_method_cached(
            &AS_ITEM,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/level/block/Block",
            "asItem",
            "()Lnet/minecraft/world/item/Item;",
            &[],
        )?;
        Ok(Item(val.l()?))
    }
}

impl<'local> AsRef<JObject<'local>> for Block<'local> {
    fn as_ref(&self) -> &JObject<'local> {
        &self.0
    }
}

impl<'local> McObject<'local> for Block<'local> {
    const JAVA_CLASS: &'static str = "net/minecraft/world/level/block/Block";
    fn from_jobject(obj: JObject<'local>) -> Self {
        Self(obj)
    }
}

#[repr(transparent)]
#[derive(Debug)]
pub struct BlockEntity<'local>(pub(crate) JObject<'local>);

impl<'local> AsRef<JObject<'local>> for BlockEntity<'local> {
    fn as_ref(&self) -> &JObject<'local> {
        &self.0
    }
}

impl<'local> McObject<'local> for BlockEntity<'local> {
    const JAVA_CLASS: &'static str = "net/minecraft/world/level/block/entity/BlockEntity";
    fn from_jobject(obj: JObject<'local>) -> Self {
        Self(obj)
    }
}

#[repr(transparent)]
#[derive(Debug)]
pub struct BlockEntityType<'local>(pub(crate) JObject<'local>);

impl<'local> AsRef<JObject<'local>> for BlockEntityType<'local> {
    fn as_ref(&self) -> &JObject<'local> {
        &self.0
    }
}

impl<'local> McObject<'local> for BlockEntityType<'local> {
    const JAVA_CLASS: &'static str = "net/minecraft/world/level/block/entity/BlockEntityType";
    fn from_jobject(obj: JObject<'local>) -> Self {
        Self(obj)
    }
}

#[repr(transparent)]
#[derive(Debug)]
pub struct SoundEvent<'local>(pub(crate) JObject<'local>);

impl<'local> AsRef<JObject<'local>> for SoundEvent<'local> {
    fn as_ref(&self) -> &JObject<'local> {
        &self.0
    }
}

impl<'local> McObject<'local> for SoundEvent<'local> {
    const JAVA_CLASS: &'static str = "net/minecraft/sounds/SoundEvent";
    fn from_jobject(obj: JObject<'local>) -> Self {
        Self(obj)
    }
}

impl<'local> SoundEvent<'local> {
    pub fn vanilla<'a>(ctx: &mut JvmContext<'a>, field_name: &str) -> Result<SoundEvent<'a>, FabricError> {
        let cls = ctx.find_class("net/minecraft/sounds/SoundEvents")?;
        for desc in [
            "Lnet/minecraft/sounds/SoundEvent;",
            "Lnet/minecraft/core/Holder$Reference;",
            "Lnet/minecraft/core/Holder;",
        ] {
            let mapped_f = crate::mappings::remap_field(
                &mut ctx.env,
                "net/minecraft/sounds/SoundEvents",
                field_name,
                desc,
            );
            let mapped_d = crate::mappings::remap_descriptor(&mut ctx.env, desc);
            match ctx.env.get_static_field(&cls, &*mapped_f, &mapped_d) {
                Ok(v) => {
                    let obj = v.l()?;
                    if desc == "Lnet/minecraft/sounds/SoundEvent;" {
                        return Ok(SoundEvent(obj));
                    }
                    static HOLDER_VAL: OnceLock<CachedMethodId> = OnceLock::new();
                    let unwrapped = call_method_cached(
                        &HOLDER_VAL,
                        &mut ctx.env,
                        &obj,
                        "net/minecraft/core/Holder",
                        "value",
                        "()Ljava/lang/Object;",
                        &[],
                    )?
                    .l()?;
                    return Ok(SoundEvent(unwrapped));
                }
                Err(_) => {
                    crate::mappings::debug_log_and_clear_exception(
                        &mut ctx.env,
                        "SoundEvent::vanilla",
                    );
                }
            }
        }
        Err(FabricError::InvalidArgument(format!(
            "SoundEvents field not found: {field_name}"
        )))
    }
}

pub fn get_vanilla_item<'local>(
    ctx: &mut JvmContext<'local>,
    field_name: &str,
) -> Result<Item<'local>, FabricError> {
    static FIELD_ID: OnceLock<CachedStaticFieldId> = OnceLock::new();
    let val = get_static_field_cached(
        &FIELD_ID,
        &mut ctx.env,
        "net/minecraft/world/item/Items",
        field_name,
        "Lnet/minecraft/world/item/Item;",
    )?;
    Ok(Item(val.l()?))
}

macro_rules! mc_simple_wrapper {
    ($(#[$meta:meta])* $name:ident, $java_cls:expr) => {
        $(#[$meta])*
        #[repr(transparent)]
        #[derive(Debug)]
        pub struct $name<'local>(pub(crate) JObject<'local>);

        impl<'local> AsRef<JObject<'local>> for $name<'local> {
            fn as_ref(&self) -> &JObject<'local> {
                &self.0
            }
        }

        impl<'local> McObject<'local> for $name<'local> {
            const JAVA_CLASS: &'static str = $java_cls;
            fn from_jobject(obj: JObject<'local>) -> Self {
                Self(obj)
            }
        }
    };
}

mc_simple_wrapper!(
    /// Wrapper for `net.minecraft.world.effect.MobEffect`.
    MobEffect,
    "net/minecraft/world/effect/MobEffect"
);
mc_simple_wrapper!(
    /// Wrapper for `net.minecraft.world.item.alchemy.Potion`.
    Potion,
    "net/minecraft/world/item/alchemy/Potion"
);
mc_simple_wrapper!(
    /// Wrapper for `net.minecraft.world.item.enchantment.Enchantment`.
    Enchantment,
    "net/minecraft/world/item/enchantment/Enchantment"
);
mc_simple_wrapper!(
    /// Wrapper for `net.minecraft.world.item.crafting.RecipeType`.
    RecipeType,
    "net/minecraft/world/item/crafting/RecipeType"
);
mc_simple_wrapper!(
    /// Wrapper for `net.minecraft.world.item.crafting.RecipeSerializer`.
    RecipeSerializer,
    "net/minecraft/world/item/crafting/RecipeSerializer"
);

/// Wrapper for `net.minecraft.world.effect.MobEffectInstance`.
#[repr(transparent)]
#[derive(Debug)]
pub struct MobEffectInstance<'local>(pub(crate) JObject<'local>);

impl<'local> MobEffectInstance<'local> {
    const CLS: &'static str = "net/minecraft/world/effect/MobEffectInstance";

    /// Constructs a [`MobEffectInstance`] adapting `Holder<MobEffect>` (`1.20.5+`/`26.3+`)
    /// and direct `MobEffect` (`1.20.1–1.20.4`) automatically.
    pub fn new(
        ctx: &mut JvmContext<'local>,
        effect: &MobEffect<'local>,
        duration_ticks: i32,
        amplifier: i32,
        ambient: bool,
        visible: bool,
    ) -> Result<Self, FabricError> {
        let holder = BuiltInRegistries::mob_effect(ctx)?.wrap_as_holder(ctx, &effect.0)?;
        let obj = ctx.call_with_version_fallback(
            "MobEffectInstance::new",
            |c| {
                static CTOR_HOLDER: OnceLock<CachedMethodId> = OnceLock::new();
                new_object_cached(
                    &CTOR_HOLDER,
                    &mut c.env,
                    Self::CLS,
                    "(Lnet/minecraft/core/Holder;IIZZ)V",
                    &[
                        JValue::Object(&holder),
                        JValue::Int(duration_ticks),
                        JValue::Int(amplifier),
                        JValue::Bool(u8::from(ambient)),
                        JValue::Bool(u8::from(visible)),
                    ],
                )
            },
            |c| {
                static CTOR_LEGACY: OnceLock<CachedMethodId> = OnceLock::new();
                new_object_cached(
                    &CTOR_LEGACY,
                    &mut c.env,
                    Self::CLS,
                    "(Lnet/minecraft/world/effect/MobEffect;IIZZ)V",
                    &[
                        JValue::Object(&effect.0),
                        JValue::Int(duration_ticks),
                        JValue::Int(amplifier),
                        JValue::Bool(u8::from(ambient)),
                        JValue::Bool(u8::from(visible)),
                    ],
                )
            },
        )?;
        Ok(Self(obj))
    }

    pub fn duration(&self, ctx: &mut JvmContext<'local>) -> Result<i32, FabricError> {
        static FID: OnceLock<CachedFieldId> = OnceLock::new();
        Ok(get_field_cached(&FID, &mut ctx.env, &self.0, Self::CLS, "duration", "I")?.i()?)
    }

    pub fn amplifier(&self, ctx: &mut JvmContext<'local>) -> Result<i32, FabricError> {
        static FID: OnceLock<CachedFieldId> = OnceLock::new();
        Ok(get_field_cached(&FID, &mut ctx.env, &self.0, Self::CLS, "amplifier", "I")?.i()?)
    }
}

impl<'local> AsRef<JObject<'local>> for MobEffectInstance<'local> {
    fn as_ref(&self) -> &JObject<'local> {
        &self.0
    }
}

impl<'local> McObject<'local> for MobEffectInstance<'local> {
    const JAVA_CLASS: &'static str = "net/minecraft/world/effect/MobEffectInstance";
    fn from_jobject(obj: JObject<'local>) -> Self {
        Self(obj)
    }
}
