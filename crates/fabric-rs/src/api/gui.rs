//! Container menu handles (`AbstractContainerMenu`, `Slot`), `MenuProvider::simple`,
//! `Screen` inspection helpers, and Fabric `ScreenEvents`.

use std::sync::OnceLock;

use jni::objects::{JObject, JValue};
use jni::JNIEnv;

use crate::api::base::{unbox_float, unbox_int, Component};
use crate::api::entity::Player;
use crate::api::world::ItemStack;
use crate::error::FabricError;
use crate::events::{
    create_dynamic_proxy, obj_closure, register_fabric_event, register_static_fabric_event,
    void_closure,
};
use crate::jni_cache::{
    call_method_cached, call_static_method_cached, get_field_cached, new_object_cached,
    CachedFieldId, CachedMethodId, CachedStaticMethodId,
};
use crate::runtime::{EnvType, JvmContext, McObject};

/// Wrapper for `net.minecraft.world.inventory.Slot`.
#[repr(transparent)]
#[derive(Debug)]
pub struct Slot<'local>(pub JObject<'local>);

impl<'local> Slot<'local> {
    const CLS: &'static str = "net/minecraft/world/inventory/Slot";

    pub fn get_item(&self, ctx: &mut JvmContext<'local>) -> Result<ItemStack<'local>, FabricError> {
        static MID: OnceLock<CachedMethodId> = OnceLock::new();
        let obj = call_method_cached(
            &MID,
            &mut ctx.env,
            &self.0,
            Self::CLS,
            "getItem",
            "()Lnet/minecraft/world/item/ItemStack;",
            &[],
        )?
        .l()?;
        Ok(ItemStack::from_jobject(obj))
    }

    pub fn has_item(&self, ctx: &mut JvmContext<'local>) -> Result<bool, FabricError> {
        static MID: OnceLock<CachedMethodId> = OnceLock::new();
        Ok(call_method_cached(&MID, &mut ctx.env, &self.0, Self::CLS, "hasItem", "()Z", &[])?.z()?)
    }

    pub fn set(
        &self,
        ctx: &mut JvmContext<'local>,
        stack: &ItemStack<'local>,
    ) -> Result<(), FabricError> {
        static MID: OnceLock<CachedMethodId> = OnceLock::new();
        call_method_cached(
            &MID,
            &mut ctx.env,
            &self.0,
            Self::CLS,
            "set",
            "(Lnet/minecraft/world/item/ItemStack;)V",
            &[JValue::Object(stack.as_jobject())],
        )?;
        Ok(())
    }

    pub fn set_changed(&self, ctx: &mut JvmContext<'local>) -> Result<(), FabricError> {
        static MID: OnceLock<CachedMethodId> = OnceLock::new();
        call_method_cached(&MID, &mut ctx.env, &self.0, Self::CLS, "setChanged", "()V", &[])?;
        Ok(())
    }

    pub fn may_place(
        &self,
        ctx: &mut JvmContext<'local>,
        stack: &ItemStack<'local>,
    ) -> Result<bool, FabricError> {
        static MID: OnceLock<CachedMethodId> = OnceLock::new();
        Ok(call_method_cached(
            &MID,
            &mut ctx.env,
            &self.0,
            Self::CLS,
            "mayPlace",
            "(Lnet/minecraft/world/item/ItemStack;)Z",
            &[JValue::Object(stack.as_jobject())],
        )?
        .z()?)
    }

    pub fn may_pickup(
        &self,
        ctx: &mut JvmContext<'local>,
        player: &Player<'local>,
    ) -> Result<bool, FabricError> {
        static MID: OnceLock<CachedMethodId> = OnceLock::new();
        Ok(call_method_cached(
            &MID,
            &mut ctx.env,
            &self.0,
            Self::CLS,
            "mayPickup",
            "(Lnet/minecraft/world/entity/player/Player;)Z",
            &[JValue::Object(player.as_jobject())],
        )?
        .z()?)
    }

    pub fn get_container_slot(&self, ctx: &mut JvmContext<'local>) -> Result<i32, FabricError> {
        static MID: OnceLock<CachedMethodId> = OnceLock::new();
        Ok(call_method_cached(
            &MID,
            &mut ctx.env,
            &self.0,
            Self::CLS,
            "getContainerSlot",
            "()I",
            &[],
        )?
        .i()?)
    }

    pub fn index(&self, ctx: &mut JvmContext<'local>) -> Result<i32, FabricError> {
        static FID: OnceLock<CachedFieldId> = OnceLock::new();
        Ok(get_field_cached(&FID, &mut ctx.env, &self.0, Self::CLS, "index", "I")?.i()?)
    }

    pub fn x(&self, ctx: &mut JvmContext<'local>) -> Result<i32, FabricError> {
        static FID: OnceLock<CachedFieldId> = OnceLock::new();
        Ok(get_field_cached(&FID, &mut ctx.env, &self.0, Self::CLS, "x", "I")?.i()?)
    }

    pub fn y(&self, ctx: &mut JvmContext<'local>) -> Result<i32, FabricError> {
        static FID: OnceLock<CachedFieldId> = OnceLock::new();
        Ok(get_field_cached(&FID, &mut ctx.env, &self.0, Self::CLS, "y", "I")?.i()?)
    }
}

impl<'local> AsRef<JObject<'local>> for Slot<'local> {
    fn as_ref(&self) -> &JObject<'local> {
        &self.0
    }
}

impl<'local> McObject<'local> for Slot<'local> {
    const JAVA_CLASS: &'static str = "net/minecraft/world/inventory/Slot";
    fn from_jobject(obj: JObject<'local>) -> Self {
        Self(obj)
    }
}

#[repr(transparent)]
#[derive(Debug)]
pub struct AbstractContainerMenu<'local>(pub JObject<'local>);

impl<'local> AbstractContainerMenu<'local> {
    const CLS: &'static str = "net/minecraft/world/inventory/AbstractContainerMenu";

    pub fn container_id(&self, ctx: &mut JvmContext<'local>) -> Result<i32, FabricError> {
        static FID: OnceLock<CachedFieldId> = OnceLock::new();
        Ok(get_field_cached(&FID, &mut ctx.env, &self.0, Self::CLS, "containerId", "I")?.i()?)
    }

    pub fn slots_count(&self, ctx: &mut JvmContext<'local>) -> Result<i32, FabricError> {
        static FID: OnceLock<CachedFieldId> = OnceLock::new();
        let list = get_field_cached(
            &FID,
            &mut ctx.env,
            &self.0,
            Self::CLS,
            "slots",
            "Lnet/minecraft/core/NonNullList;",
        )?
        .l()?;
        static SIZE_MID: OnceLock<CachedMethodId> = OnceLock::new();
        Ok(call_method_cached(&SIZE_MID, &mut ctx.env, &list, "java/util/List", "size", "()I", &[])?.i()?)
    }

    pub fn get_slot(
        &self,
        ctx: &mut JvmContext<'local>,
        index: i32,
    ) -> Result<Slot<'local>, FabricError> {
        static MID: OnceLock<CachedMethodId> = OnceLock::new();
        let obj = call_method_cached(
            &MID,
            &mut ctx.env,
            &self.0,
            Self::CLS,
            "getSlot",
            "(I)Lnet/minecraft/world/inventory/Slot;",
            &[JValue::Int(index)],
        )?
        .l()?;
        Ok(Slot(obj))
    }

    pub fn get_slot_item(
        &self,
        ctx: &mut JvmContext<'local>,
        index: i32,
    ) -> Result<ItemStack<'local>, FabricError> {
        self.get_slot(ctx, index)?.get_item(ctx)
    }

    pub fn set_slot_item(
        &self,
        ctx: &mut JvmContext<'local>,
        index: i32,
        stack: &ItemStack<'local>,
    ) -> Result<(), FabricError> {
        let slot = self.get_slot(ctx, index)?;
        slot.set(ctx, stack)?;
        slot.set_changed(ctx)
    }

    pub fn broadcast_changes(&self, ctx: &mut JvmContext<'local>) -> Result<(), FabricError> {
        static MID: OnceLock<CachedMethodId> = OnceLock::new();
        call_method_cached(&MID, &mut ctx.env, &self.0, Self::CLS, "broadcastChanges", "()V", &[])?;
        Ok(())
    }

    pub fn still_valid(
        &self,
        ctx: &mut JvmContext<'local>,
        player: &Player<'local>,
    ) -> Result<bool, FabricError> {
        static MID: OnceLock<CachedMethodId> = OnceLock::new();
        Ok(call_method_cached(
            &MID,
            &mut ctx.env,
            &self.0,
            Self::CLS,
            "stillValid",
            "(Lnet/minecraft/world/entity/player/Player;)Z",
            &[JValue::Object(player.as_jobject())],
        )?
        .z()?)
    }

    pub fn get_carried(&self, ctx: &mut JvmContext<'local>) -> Result<ItemStack<'local>, FabricError> {
        static MID: OnceLock<CachedMethodId> = OnceLock::new();
        let obj = call_method_cached(
            &MID,
            &mut ctx.env,
            &self.0,
            Self::CLS,
            "getCarried",
            "()Lnet/minecraft/world/item/ItemStack;",
            &[],
        )?
        .l()?;
        Ok(ItemStack::from_jobject(obj))
    }
}

impl<'local> AsRef<JObject<'local>> for AbstractContainerMenu<'local> {
    fn as_ref(&self) -> &JObject<'local> {
        &self.0
    }
}

impl<'local> McObject<'local> for AbstractContainerMenu<'local> {
    const JAVA_CLASS: &'static str = "net/minecraft/world/inventory/AbstractContainerMenu";
    fn from_jobject(obj: JObject<'local>) -> Self {
        Self(obj)
    }
}

#[repr(transparent)]
#[derive(Debug)]
pub struct MenuProvider<'local>(pub JObject<'local>);

impl<'local> MenuProvider<'local> {
    /// Creates a `net.minecraft.world.SimpleMenuProvider` backed by a Rust `MenuConstructor` closure.
    pub fn simple<F>(
        ctx: &mut JvmContext<'local>,
        title: &Component<'local>,
        mut create_menu: F,
    ) -> Result<Self, FabricError>
    where
        F: for<'a> FnMut(
                &mut JvmContext<'a>,
                i32,
                &JObject<'a>,
                &Player<'a>,
            ) -> Result<AbstractContainerMenu<'a>, FabricError>
            + Send
            + 'static,
    {
        let closure = obj_closure(move |env: &mut JNIEnv, args: &[JObject]| {
            let mut inner = JvmContext::from_env(unsafe { JNIEnv::from_raw(env.get_raw()) }?);
            let container_id = unbox_int(&mut inner, &args[0])?;
            let player = inner.borrow::<Player>(&args[2]);
            let menu = create_menu(&mut inner, container_id, &args[1], &player)?;
            Ok(menu.0)
        });
        let menu_ctor = create_dynamic_proxy(
            &mut ctx.env,
            "net/minecraft/world/inventory/MenuConstructor",
            closure,
        )?;
        static CTOR: OnceLock<CachedMethodId> = OnceLock::new();
        let obj = new_object_cached(
            &CTOR,
            &mut ctx.env,
            "net/minecraft/world/SimpleMenuProvider",
            "(Lnet/minecraft/world/inventory/MenuConstructor;Lnet/minecraft/network/chat/Component;)V",
            &[JValue::Object(&menu_ctor), JValue::Object(title.as_jobject())],
        )?;
        Ok(Self(obj))
    }
}

impl<'local> AsRef<JObject<'local>> for MenuProvider<'local> {
    fn as_ref(&self) -> &JObject<'local> {
        &self.0
    }
}

impl<'local> McObject<'local> for MenuProvider<'local> {
    const JAVA_CLASS: &'static str = "net/minecraft/world/MenuProvider";
    fn from_jobject(obj: JObject<'local>) -> Self {
        Self(obj)
    }
}

#[repr(transparent)]
#[derive(Debug)]
pub struct ExtendedMenuType<'local>(pub JObject<'local>);

#[repr(transparent)]
#[derive(Debug)]
pub struct Screen<'local>(pub JObject<'local>);

impl<'local> Screen<'local> {
    const CLS: &'static str = "net/minecraft/client/gui/screens/Screen";

    pub fn title(&self, ctx: &mut JvmContext<'local>) -> Result<Component<'local>, FabricError> {
        ctx.call_with_version_fallback(
            "Screen::title",
            |c| {
                static MID: OnceLock<CachedMethodId> = OnceLock::new();
                let obj = call_method_cached(
                    &MID,
                    &mut c.env,
                    &self.0,
                    Self::CLS,
                    "getTitle",
                    "()Lnet/minecraft/network/chat/Component;",
                    &[],
                )?
                .l()?;
                Ok(Component::from_jobject(obj))
            },
            |c| {
                static FID: OnceLock<CachedFieldId> = OnceLock::new();
                let obj = get_field_cached(
                    &FID,
                    &mut c.env,
                    &self.0,
                    Self::CLS,
                    "title",
                    "Lnet/minecraft/network/chat/Component;",
                )?
                .l()?;
                Ok(Component::from_jobject(obj))
            },
        )
    }

    pub fn width(&self, ctx: &mut JvmContext<'local>) -> Result<i32, FabricError> {
        static FID: OnceLock<CachedFieldId> = OnceLock::new();
        Ok(get_field_cached(&FID, &mut ctx.env, &self.0, Self::CLS, "width", "I")?.i()?)
    }

    pub fn height(&self, ctx: &mut JvmContext<'local>) -> Result<i32, FabricError> {
        static FID: OnceLock<CachedFieldId> = OnceLock::new();
        Ok(get_field_cached(&FID, &mut ctx.env, &self.0, Self::CLS, "height", "I")?.i()?)
    }

    pub fn on_close(&self, ctx: &mut JvmContext<'local>) -> Result<(), FabricError> {
        static MID: OnceLock<CachedMethodId> = OnceLock::new();
        call_method_cached(&MID, &mut ctx.env, &self.0, Self::CLS, "onClose", "()V", &[])?;
        Ok(())
    }
}

impl<'local> AsRef<JObject<'local>> for Screen<'local> {
    fn as_ref(&self) -> &JObject<'local> {
        &self.0
    }
}

impl<'local> McObject<'local> for Screen<'local> {
    const JAVA_CLASS: &'static str = "net/minecraft/client/gui/screens/Screen";
    fn from_jobject(obj: JObject<'local>) -> Self {
        Self(obj)
    }
}

pub struct ScreenEvents;

impl ScreenEvents {
    const CLS: &'static str = "net/fabricmc/fabric/api/client/screen/v1/ScreenEvents";

    fn reg_init_event<F>(
        ctx: &mut JvmContext<'_>,
        field: &str,
        iface: &str,
        mut f: F,
    ) -> Result<(), FabricError>
    where
        F: for<'a> FnMut(&mut JvmContext<'a>, &JObject<'a>, &Screen<'a>, i32, i32) -> Result<(), FabricError>
            + Send
            + 'static,
    {
        if ctx.env_type() != EnvType::Client {
            return Ok(());
        }
        let closure = void_closure(move |env: &mut JNIEnv, args: &[JObject]| {
            let mut inner = JvmContext::from_env(unsafe { JNIEnv::from_raw(env.get_raw()) }?);
            let screen = inner.borrow::<Screen>(&args[1]);
            let w = unbox_int(&mut inner, &args[2])?;
            let h = unbox_int(&mut inner, &args[3])?;
            f(&mut inner, &args[0], &screen, w, h)
        });
        register_static_fabric_event(&mut ctx.env, Self::CLS, field, iface, closure)
    }

    fn reg_render_event<F>(
        ctx: &mut JvmContext<'_>,
        screen: &Screen<'_>,
        primary_method: &str,
        primary_iface: &str,
        fallback_method: &str,
        fallback_iface: &str,
        f: F,
    ) -> Result<(), FabricError>
    where
        F: for<'a> FnMut(
                &mut JvmContext<'a>,
                &Screen<'a>,
                &JObject<'a>,
                i32,
                i32,
                f32,
            ) -> Result<(), FabricError>
            + Send
            + 'static,
    {
        if ctx.env_type() != EnvType::Client {
            return Ok(());
        }
        let cb = std::sync::Arc::new(std::sync::Mutex::new(f));
        let cb_p = std::sync::Arc::clone(&cb);
        let cb_f = cb;
        let invoke_render = move |cb_ref: &std::sync::Arc<std::sync::Mutex<F>>,
                                  env: &mut JNIEnv,
                                  args: &[JObject]|
              -> Result<(), FabricError> {
            let mut inner = JvmContext::from_env(unsafe { JNIEnv::from_raw(env.get_raw()) }?);
            let scr = inner.borrow::<Screen>(&args[0]);
            let mx = unbox_int(&mut inner, &args[2])?;
            let my = unbox_int(&mut inner, &args[3])?;
            let delta = unbox_float(&mut inner, &args[4])?;
            let mut guard = cb_ref
                .lock()
                .map_err(|_| FabricError::Internal("ScreenEvents callback lock poisoned".into()))?;
            (*guard)(&mut inner, &scr, &args[1], mx, my, delta)
        };
        let desc = crate::mappings::remap_descriptor(
            &mut ctx.env,
            "(Lnet/minecraft/client/gui/screens/Screen;)Lnet/fabricmc/fabric/api/event/Event;",
        );
        let cls_name = Self::CLS;
        let scr_obj = &screen.0;
        let p_method = primary_method.to_string();
        let p_iface = primary_iface.to_string();
        let f_method = fallback_method.to_string();
        let f_iface = fallback_iface.to_string();

        let desc_p = desc;
        let desc_f = desc_p.clone();
        ctx.call_with_version_fallback(
            primary_method,
            move |c| {
                let cls = c.find_class(cls_name)?;
                let event_obj = c
                    .env
                    .call_static_method(cls, &p_method, &desc_p, &[JValue::Object(scr_obj)])?
                    .l()?;
                let closure = void_closure(move |env, args| invoke_render(&cb_p, env, args));
                register_fabric_event(&mut c.env, &event_obj, &p_iface, closure)
            },
            move |c| {
                let cls = c.find_class(cls_name)?;
                let event_obj = c
                    .env
                    .call_static_method(cls, &f_method, &desc_f, &[JValue::Object(scr_obj)])?
                    .l()?;
                let closure = void_closure(move |env, args| invoke_render(&cb_f, env, args));
                register_fabric_event(&mut c.env, &event_obj, &f_iface, closure)
            },
        )
    }

    pub fn before_init<F>(ctx: &mut JvmContext<'_>, f: F) -> Result<(), FabricError>
    where
        F: for<'a> FnMut(&mut JvmContext<'a>, &JObject<'a>, &Screen<'a>, i32, i32) -> Result<(), FabricError>
            + Send
            + 'static,
    {
        Self::reg_init_event(
            ctx,
            "BEFORE_INIT",
            "net/fabricmc/fabric/api/client/screen/v1/ScreenEvents$BeforeInit",
            f,
        )
    }

    pub fn after_init<F>(ctx: &mut JvmContext<'_>, f: F) -> Result<(), FabricError>
    where
        F: for<'a> FnMut(&mut JvmContext<'a>, &JObject<'a>, &Screen<'a>, i32, i32) -> Result<(), FabricError>
            + Send
            + 'static,
    {
        Self::reg_init_event(
            ctx,
            "AFTER_INIT",
            "net/fabricmc/fabric/api/client/screen/v1/ScreenEvents$AfterInit",
            f,
        )
    }

    /// Registers a per-screen pre-render listener (`beforeRender` on `<= 1.21.11`,
    /// `beforeExtract` on `26.3+`).
    pub fn before_render<F>(
        ctx: &mut JvmContext<'_>,
        screen: &Screen<'_>,
        f: F,
    ) -> Result<(), FabricError>
    where
        F: for<'a> FnMut(
                &mut JvmContext<'a>,
                &Screen<'a>,
                &JObject<'a>,
                i32,
                i32,
                f32,
            ) -> Result<(), FabricError>
            + Send
            + 'static,
    {
        Self::reg_render_event(
            ctx,
            screen,
            "beforeRender",
            "net/fabricmc/fabric/api/client/screen/v1/ScreenEvents$BeforeRender",
            "beforeExtract",
            "net/fabricmc/fabric/api/client/screen/v1/ScreenEvents$BeforeExtract",
            f,
        )
    }

    /// Registers a per-screen post-render listener (`afterRender` on `<= 1.21.11`,
    /// `afterExtract` on `26.3+`).
    pub fn after_render<F>(
        ctx: &mut JvmContext<'_>,
        screen: &Screen<'_>,
        f: F,
    ) -> Result<(), FabricError>
    where
        F: for<'a> FnMut(
                &mut JvmContext<'a>,
                &Screen<'a>,
                &JObject<'a>,
                i32,
                i32,
                f32,
            ) -> Result<(), FabricError>
            + Send
            + 'static,
    {
        Self::reg_render_event(
            ctx,
            screen,
            "afterRender",
            "net/fabricmc/fabric/api/client/screen/v1/ScreenEvents$AfterRender",
            "afterExtract",
            "net/fabricmc/fabric/api/client/screen/v1/ScreenEvents$AfterExtract",
            f,
        )
    }

    pub fn remove<F>(
        ctx: &mut JvmContext<'_>,
        screen: &Screen<'_>,
        mut f: F,
    ) -> Result<(), FabricError>
    where
        F: for<'a> FnMut(&mut JvmContext<'a>, &Screen<'a>) -> Result<(), FabricError>
            + Send
            + 'static,
    {
        if ctx.env_type() != EnvType::Client {
            return Ok(());
        }
        static REMOVE_ID: OnceLock<CachedStaticMethodId> = OnceLock::new();
        let event_obj = call_static_method_cached(
            &REMOVE_ID,
            &mut ctx.env,
            Self::CLS,
            "remove",
            "(Lnet/minecraft/client/gui/screens/Screen;)Lnet/fabricmc/fabric/api/event/Event;",
            &[JValue::Object(&screen.0)],
        )?
        .l()?;
        let closure = void_closure(move |env: &mut JNIEnv, args: &[JObject]| {
            let mut inner = JvmContext::from_env(unsafe { JNIEnv::from_raw(env.get_raw()) }?);
            let scr = inner.borrow::<Screen>(&args[0]);
            f(&mut inner, &scr)
        });
        register_fabric_event(
            &mut ctx.env,
            &event_obj,
            "net/fabricmc/fabric/api/client/screen/v1/ScreenEvents$Remove",
            closure,
        )
    }
}
