//! Dynamic JVM `Proxy` creation and Fabric `Event<T>` registration backed by `NativeBridge`.

use std::sync::OnceLock;

use fabric_rs_core::metadata::META_MAGIC_HEADER;
use jni::objects::{JClass, JObject, JObjectArray, JValue};
use jni::sys::{jlong, jobject, jobjectArray};
use jni::{JNIEnv, NativeMethod};

use crate::error::FabricError;
use crate::panic_guard;
use crate::runtime;

// Embedded linker metadata emitted ONLY if `ensure_bridge_registered` is linked into the mod binary.
const BRIDGE_META_JSON: &[u8] = br#"{"kind":"UsesDynamicBridge"}"#;

#[cfg_attr(any(target_os = "linux", target_os = "android", target_os = "freebsd"), unsafe(link_section = ".flr_meta"))]
#[cfg_attr(target_os = "windows", unsafe(link_section = ".flrmeta"))]
#[cfg_attr(target_os = "macos", unsafe(link_section = "__DATA,__flr_meta"))]
static BRIDGE_META_MARKER: [u8; 8 + 4 + 28] = {
    let mut buf = [0u8; 40];
    let mut i = 0;
    while i < 8 {
        buf[i] = META_MAGIC_HEADER[i];
        i += 1;
    }
    let len_bytes = 28u32.to_le_bytes();
    buf[8] = len_bytes[0];
    buf[9] = len_bytes[1];
    buf[10] = len_bytes[2];
    buf[11] = len_bytes[3];
    let mut j = 0;
    while j < 28 {
        buf[12 + j] = BRIDGE_META_JSON[j];
        j += 1;
    }
    buf
};

static BRIDGE_REGISTERED: OnceLock<bool> = OnceLock::new();

pub type RustEventClosure = Box<
    dyn for<'a> FnMut(&mut JNIEnv<'a>, &[JObject<'a>]) -> Result<JObject<'a>, FabricError>
        + Send
        + 'static,
>;

pub fn void_closure(
    mut f: impl for<'a> FnMut(&mut JNIEnv<'a>, &[JObject<'a>]) -> Result<(), FabricError>
        + Send
        + 'static,
) -> RustEventClosure {
    Box::new(move |env, args| {
        f(env, args)?;
        Ok(JObject::null())
    })
}

pub fn obj_closure(
    f: impl for<'a> FnMut(&mut JNIEnv<'a>, &[JObject<'a>]) -> Result<JObject<'a>, FabricError>
        + Send
        + 'static,
) -> RustEventClosure {
    Box::new(f)
}

pub fn extract_jobject_array<'local>(
    env: &mut JNIEnv<'local>,
    raw: jobjectArray,
) -> Result<Vec<JObject<'local>>, FabricError> {
    if raw.is_null() {
        return Ok(Vec::new());
    }
    let arr = unsafe { JObjectArray::from_raw(raw) };
    let len = env.get_array_length(&arr)?;
    let mut out = Vec::with_capacity(len as usize);
    for idx in 0..len {
        out.push(env.get_object_array_element(&arr, idx)?);
    }
    std::mem::forget(arr);
    Ok(out)
}

fn ensure_bridge_registered<'local>(env: &mut JNIEnv<'local>) -> Result<JClass<'local>, FabricError> {
    // Keep BRIDGE_META_MARKER alive if and only if dynamic proxies are actually used by the mod.
    let _marker_byte = unsafe { std::ptr::read_volatile(&BRIDGE_META_MARKER[0]) };

    let bridge_internal = format!("{}/NativeBridge", runtime::mod_base_package());
    let cls = env.find_class(&bridge_internal)?;

    if BRIDGE_REGISTERED.get().is_none() {
        let method = NativeMethod {
            name: "invokeNativeClosure".into(),
            sig: "(JLjava/lang/Object;Ljava/lang/reflect/Method;[Ljava/lang/Object;)Ljava/lang/Object;".into(),
            fn_ptr: native_invoke_closure as *mut std::ffi::c_void,
        };
        env.register_native_methods(&cls, &[method])?;
        let _ = BRIDGE_REGISTERED.set(true);
    }

    Ok(cls)
}

/// Creates a Java `Proxy` implementing `interface_name` and forwarding invocations to `closure`.
pub fn create_dynamic_proxy<'local>(
    env: &mut JNIEnv<'local>,
    interface_name: &str,
    closure: RustEventClosure,
) -> Result<JObject<'local>, FabricError> {
    let bridge_cls = ensure_bridge_registered(env)?;
    let thin_ptr = Box::into_raw(Box::new(closure)) as jlong;
    let bridge_obj = env.new_object(&bridge_cls, "(J)V", &[JValue::Long(thin_ptr)])?;

    let class_loader = env
        .call_method(&bridge_cls, "getClassLoader", "()Ljava/lang/ClassLoader;", &[])?
        .l()?;

    let mapped_iface = crate::mappings::remap_class(env, interface_name);
    let iface_dot = mapped_iface.replace('/', ".");
    let iface_jstr = env.new_string(&iface_dot)?;
    let listener_class = env
        .call_method(
            &class_loader,
            "loadClass",
            "(Ljava/lang/String;)Ljava/lang/Class;",
            &[JValue::Object(&iface_jstr.into())],
        )?
        .l()?;

    let class_cls = env.find_class("java/lang/Class")?;
    let interfaces_arr = env.new_object_array(1, class_cls, listener_class)?;

    let proxy_cls = env.find_class("java/lang/reflect/Proxy")?;
    let proxy = env
        .call_static_method(
            proxy_cls,
            "newProxyInstance",
            "(Ljava/lang/ClassLoader;[Ljava/lang/Class;Ljava/lang/reflect/InvocationHandler;)Ljava/lang/Object;",
            &[
                JValue::Object(&class_loader),
                JValue::Object(&interfaces_arr.into()),
                JValue::Object(&bridge_obj),
            ],
        )?
        .l()?;

    Ok(proxy)
}

/// Registers a Rust closure onto a Fabric `net.fabricmc.fabric.api.event.Event<T>` instance.
pub fn register_fabric_event(
    env: &mut JNIEnv,
    event_instance: &JObject,
    listener_interface_name: &str,
    closure: RustEventClosure,
) -> Result<(), FabricError> {
    let proxy = create_dynamic_proxy(env, listener_interface_name, closure)?;
    env.call_method(
        event_instance,
        "register",
        "(Ljava/lang/Object;)V",
        &[JValue::Object(&proxy)],
    )?;
    Ok(())
}

/// Reads a static `Event<T>` field on a Fabric API event class and registers `closure`.
pub fn register_static_fabric_event(
    env: &mut JNIEnv,
    event_holder_class: &str,
    field_name: &str,
    listener_interface_name: &str,
    closure: RustEventClosure,
) -> Result<(), FabricError> {
    let cls = crate::jni_cache::find_class_mapped(env, event_holder_class)?;
    let event_obj = env
        .get_static_field(&cls, field_name, "Lnet/fabricmc/fabric/api/event/Event;")?
        .l()?;
    register_fabric_event(env, &event_obj, listener_interface_name, closure)
}

extern "system" fn native_invoke_closure(
    mut env: JNIEnv,
    _class: JClass,
    closure_ptr: jlong,
    _proxy: jobject,
    _method: jobject,
    args_raw: jobjectArray,
) -> jobject {
    panic_guard::catch_and_throw_obj(&mut env, |env| {
        if closure_ptr == 0 {
            return Ok(JObject::null());
        }
        let closure = unsafe { &mut *(closure_ptr as *mut RustEventClosure) };
        let args = extract_jobject_array(env, args_raw)?;
        closure(env, &args)
    })
}
