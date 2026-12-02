//! Creative mode tabs (`CreativeTabs`) and version-adaptive `CreativeModeTabEvents`.

use std::sync::OnceLock;

use jni::objects::{JObject, JValue};
use jni::JNIEnv;

use crate::api::base::{Component, Identifier, ResourceKey};
use crate::api::registry::{BuiltInRegistries, Item};
use crate::api::world::ItemStack;
use crate::error::FabricError;
use crate::events::{create_dynamic_proxy, obj_closure, register_fabric_event, void_closure};
use crate::jni_cache::{call_method_cached, call_static_method_cached, CachedMethodId, CachedStaticMethodId};
use crate::runtime::{JvmContext, McObject};

pub struct CreativeTabs;

impl CreativeTabs {
    pub fn building_blocks() -> Identifier {
        Identifier::vanilla("building_blocks")
    }
    pub fn colored_blocks() -> Identifier {
        Identifier::vanilla("colored_blocks")
    }
    pub fn natural_blocks() -> Identifier {
        Identifier::vanilla("natural_blocks")
    }
    pub fn functional_blocks() -> Identifier {
        Identifier::vanilla("functional_blocks")
    }
    pub fn redstone_blocks() -> Identifier {
        Identifier::vanilla("redstone_blocks")
    }
    pub fn tools_and_utilities() -> Identifier {
        Identifier::vanilla("tools_and_utilities")
    }
    pub fn combat() -> Identifier {
        Identifier::vanilla("combat")
    }
    pub fn food_and_drinks() -> Identifier {
        Identifier::vanilla("food_and_drinks")
    }
    pub fn ingredients() -> Identifier {
        Identifier::vanilla("ingredients")
    }
    pub fn spawn_eggs() -> Identifier {
        Identifier::vanilla("spawn_eggs")
    }
}

#[repr(transparent)]
#[derive(Debug)]
pub struct CreativeTabOutput<'local>(pub JObject<'local>);

impl<'local> CreativeTabOutput<'local> {
    pub fn accept_item(
        &self,
        ctx: &mut JvmContext<'local>,
        item: &Item<'local>,
    ) -> Result<(), FabricError> {
        let stack = crate::api::world::ItemStack::new(ctx, item, 1)?;
        // `CreativeModeTab$Output.accept(ItemStack)` works on both MC 1.20.x–1.21.x and 26.3+.
        // If `accept` fails, fall back cleanly to Fabric API `prepend(ItemLike)` on either 26.3 or <=1.21.x.
        static ACCEPT_ID: OnceLock<CachedMethodId> = OnceLock::new();
        static PREPEND_MODERN_ID: OnceLock<CachedMethodId> = OnceLock::new();
        static PREPEND_LEGACY_ID: OnceLock<CachedMethodId> = OnceLock::new();
        if call_method_cached(
            &ACCEPT_ID,
            &mut ctx.env,
            &self.0,
            "net/minecraft/world/item/CreativeModeTab$Output",
            "accept",
            "(Lnet/minecraft/world/item/ItemStack;)V",
            &[JValue::Object(stack.as_jobject())],
        )
        .is_ok()
        {
            return Ok(());
        }
        crate::mappings::debug_log_and_clear_exception(&mut ctx.env, "CreativeTabOutput::accept");
        if ctx.has_class("net/fabricmc/fabric/api/creativetab/v1/FabricCreativeModeTabOutput") {
            call_method_cached(
                &PREPEND_MODERN_ID,
                &mut ctx.env,
                &self.0,
                "net/fabricmc/fabric/api/creativetab/v1/FabricCreativeModeTabOutput",
                "prepend",
                "(Lnet/minecraft/world/level/ItemLike;)V",
                &[JValue::Object(item.as_jobject())],
            )?;
        } else {
            call_method_cached(
                &PREPEND_LEGACY_ID,
                &mut ctx.env,
                &self.0,
                "net/fabricmc/fabric/api/itemgroup/v1/FabricItemGroupEntries",
                "prepend",
                "(Lnet/minecraft/world/level/ItemLike;)V",
                &[JValue::Object(item.as_jobject())],
            )?;
        }
        Ok(())
    }
}

/// Adapts Fabric `CreativeModeTabEvents` (MC 26.x+) and `ItemGroupEvents` (MC <= 1.21.x).
pub struct CreativeModeTabEvents;

impl CreativeModeTabEvents {
    pub fn modify_output<F>(
        ctx: &mut JvmContext<'_>,
        tab_id: &Identifier,
        mut f: F,
    ) -> Result<(), FabricError>
    where
        F: for<'a> FnMut(&mut JvmContext<'a>, &CreativeTabOutput<'a>) -> Result<(), FabricError>
            + Send
            + 'static,
    {
        let reg_key = BuiltInRegistries::key(ctx, "CREATIVE_MODE_TAB")?;
        let tab_key = ResourceKey::create(ctx, &reg_key, tab_id)?;

        static HAS_CREATIVE_TAB_EVENTS: OnceLock<bool> = OnceLock::new();
        let is_modern = *HAS_CREATIVE_TAB_EVENTS.get_or_init(|| {
            ctx.has_class("net/fabricmc/fabric/api/creativetab/v1/CreativeModeTabEvents")
        });

        let (events_cls, method_name, listener_iface) = if is_modern {
            (
                "net/fabricmc/fabric/api/creativetab/v1/CreativeModeTabEvents",
                "modifyOutputEvent",
                "net/fabricmc/fabric/api/creativetab/v1/CreativeModeTabEvents$ModifyOutput",
            )
        } else {
            (
                "net/fabricmc/fabric/api/itemgroup/v1/ItemGroupEvents",
                "modifyEntriesEvent",
                "net/fabricmc/fabric/api/itemgroup/v1/ItemGroupEvents$ModifyEntries",
            )
        };

        static MOD_OUT_EVENT: OnceLock<CachedStaticMethodId> = OnceLock::new();
        let event_obj = call_static_method_cached(
            &MOD_OUT_EVENT,
            &mut ctx.env,
            events_cls,
            method_name,
            "(Lnet/minecraft/resources/ResourceKey;)Lnet/fabricmc/fabric/api/event/Event;",
            &[JValue::Object(tab_key.as_jobject())],
        )?
        .l()?;

        let closure = void_closure(move |env: &mut JNIEnv, args: &[JObject]| {
            let mut inner = JvmContext::from_env(unsafe { JNIEnv::from_raw(env.get_raw()) }?);
            let output = std::mem::ManuallyDrop::new(CreativeTabOutput(unsafe {
                JObject::from_raw(args[0].as_raw())
            }));
            f(&mut inner, &output)
        });

        register_fabric_event(&mut ctx.env, &event_obj, listener_iface, closure)
    }
}

pub struct FabricCreativeModeTab;

impl FabricCreativeModeTab {
    pub fn builder<'local>(ctx: &mut JvmContext<'local>) -> Result<JObject<'local>, FabricError> {
        let cls = if ctx.has_class("net/fabricmc/fabric/api/creativetab/v1/FabricCreativeModeTab") {
            "net/fabricmc/fabric/api/creativetab/v1/FabricCreativeModeTab"
        } else {
            "net/fabricmc/fabric/api/itemgroup/v1/FabricItemGroup"
        };
        let jcls = ctx.find_class(cls)?;
        let desc = crate::mappings::remap_descriptor(
            &mut ctx.env,
            "()Lnet/minecraft/world/item/CreativeModeTab$Builder;",
        );
        Ok(ctx
            .env
            .call_static_method(jcls, "builder", &desc, &[])?
            .l()?)
    }

    pub fn title<'local>(
        ctx: &mut JvmContext<'local>,
        builder: &JObject<'local>,
        title: &Component<'local>,
    ) -> Result<JObject<'local>, FabricError> {
        static MID: OnceLock<CachedMethodId> = OnceLock::new();
        Ok(call_method_cached(
            &MID,
            &mut ctx.env,
            builder,
            "net/minecraft/world/item/CreativeModeTab$Builder",
            "title",
            "(Lnet/minecraft/network/chat/Component;)Lnet/minecraft/world/item/CreativeModeTab$Builder;",
            &[JValue::Object(title.as_jobject())],
        )?
        .l()?)
    }

    pub fn icon<'local>(
        ctx: &mut JvmContext<'local>,
        builder: &JObject<'local>,
        icon_stack: &ItemStack<'local>,
    ) -> Result<JObject<'local>, FabricError> {
        let icon_global = ctx.persist(icon_stack)?;
        let supplier_proxy = create_dynamic_proxy(
            &mut ctx.env,
            "java/util/function/Supplier",
            obj_closure(move |env, _args| {
                let obj = env.new_local_ref(icon_global.as_obj())?;
                Ok(obj)
            }),
        )?;
        static MID: OnceLock<CachedMethodId> = OnceLock::new();
        Ok(call_method_cached(
            &MID,
            &mut ctx.env,
            builder,
            "net/minecraft/world/item/CreativeModeTab$Builder",
            "icon",
            "(Ljava/util/function/Supplier;)Lnet/minecraft/world/item/CreativeModeTab$Builder;",
            &[JValue::Object(&supplier_proxy)],
        )?
        .l()?)
    }

    /// Lazily constructs the icon `ItemStack` inside `Supplier.get()` so registries/components
    /// don't need to be frozen at `ModInitializer` time (required on MC 26.x+).
    pub fn icon_item<'local>(
        ctx: &mut JvmContext<'local>,
        builder: &JObject<'local>,
        item: &Item<'local>,
    ) -> Result<JObject<'local>, FabricError> {
        let item_global = ctx.persist(item)?;
        let supplier_proxy = create_dynamic_proxy(
            &mut ctx.env,
            "java/util/function/Supplier",
            obj_closure(move |env, _args| {
                let mut inner = JvmContext::from_env_ref(env);
                let item_local: Item<'_> = item_global.borrow(&mut inner)?;
                let stack = ItemStack::new(&mut inner, &item_local, 1)?;
                Ok(stack.into_jobject())
            }),
        )?;
        static MID: OnceLock<CachedMethodId> = OnceLock::new();
        Ok(call_method_cached(
            &MID,
            &mut ctx.env,
            builder,
            "net/minecraft/world/item/CreativeModeTab$Builder",
            "icon",
            "(Ljava/util/function/Supplier;)Lnet/minecraft/world/item/CreativeModeTab$Builder;",
            &[JValue::Object(&supplier_proxy)],
        )?
        .l()?)
    }

    pub fn build<'local>(
        ctx: &mut JvmContext<'local>,
        builder: &JObject<'local>,
    ) -> Result<JObject<'local>, FabricError> {
        static MID: OnceLock<CachedMethodId> = OnceLock::new();
        Ok(call_method_cached(
            &MID,
            &mut ctx.env,
            builder,
            "net/minecraft/world/item/CreativeModeTab$Builder",
            "build",
            "()Lnet/minecraft/world/item/CreativeModeTab;",
            &[],
        )?
        .l()?)
    }
}
