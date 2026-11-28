//! Container menu handles, screen wrappers, and Fabric `ScreenEvents`.

use jni::objects::JObject;
use jni::JNIEnv;

use crate::error::FabricError;
use crate::events::{register_static_fabric_event, void_closure};
use crate::runtime::{EnvType, JvmContext};

#[repr(transparent)]
#[derive(Debug)]
pub struct AbstractContainerMenu<'local>(pub JObject<'local>);

#[repr(transparent)]
#[derive(Debug)]
pub struct MenuProvider<'local>(pub JObject<'local>);

#[repr(transparent)]
#[derive(Debug)]
pub struct ExtendedMenuType<'local>(pub JObject<'local>);

#[repr(transparent)]
#[derive(Debug)]
pub struct Screen<'local>(pub JObject<'local>);

pub struct ScreenEvents;

impl ScreenEvents {
    pub fn after_init<F>(ctx: &mut JvmContext<'_>, mut f: F) -> Result<(), FabricError>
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
            let screen = Screen(unsafe { JObject::from_raw(args[1].as_raw()) });
            let w = inner.env.call_method(&args[2], "intValue", "()I", &[])?.i()?;
            let h = inner.env.call_method(&args[3], "intValue", "()I", &[])?.i()?;
            let r = f(&mut inner, &args[0], &screen, w, h);
            std::mem::forget(screen);
            r
        });
        register_static_fabric_event(
            &mut ctx.env,
            "net/fabricmc/fabric/api/client/screen/v1/ScreenEvents",
            "AFTER_INIT",
            "net/fabricmc/fabric/api/client/screen/v1/ScreenEvents$AfterInit",
            closure,
        )
    }
}
