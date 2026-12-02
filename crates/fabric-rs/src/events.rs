//! Dynamic JVM `Proxy` creation and Fabric `Event<T>` registration backed by `NativeBridge`.

use std::collections::HashSet;
use std::sync::{Mutex, OnceLock};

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
static ACTIVE_CLOSURES: OnceLock<Mutex<HashSet<usize>>> = OnceLock::new();

fn active_closures() -> &'static Mutex<HashSet<usize>> {
    ACTIVE_CLOSURES.get_or_init(|| Mutex::new(HashSet::new()))
}

/// Returns the number of currently live dynamic-proxy Rust closures awaiting JVM GC cleanup.
pub fn active_closure_count() -> usize {
    active_closures().lock().map(|g| g.len()).unwrap_or(0)
}

fn track_handler_ptr(handler: ClosureHandler) -> jlong {
    let raw_ptr = Box::into_raw(Box::new(handler)) as usize;
    if let Ok(mut guard) = active_closures().lock() {
        guard.insert(raw_ptr);
    }
    raw_ptr as jlong
}

fn reclaim_closure_ptr(raw: jlong) -> bool {
    if raw == 0 {
        return false;
    }
    let key = raw as usize;
    let removed = active_closures()
        .lock()
        .map(|mut g| g.remove(&key))
        .unwrap_or(false);
    if removed {
        unsafe {
            drop(Box::from_raw(key as *mut ClosureHandler));
        }
        true
    } else {
        false
    }
}

pub type RustEventClosure = Box<
    dyn for<'a> FnMut(&mut JNIEnv<'a>, &[JObject<'a>]) -> Result<JObject<'a>, FabricError>
        + Send
        + 'static,
>;

/// Multi-method dynamic proxy closure receiving `(env, method_name, args)`.
pub type RustNamedClosure = Box<
    dyn for<'a> FnMut(&mut JNIEnv<'a>, &str, &[JObject<'a>]) -> Result<JObject<'a>, FabricError>
        + Send
        + 'static,
>;

enum ClosureHandler {
    Simple(RustEventClosure),
    Named(RustNamedClosure),
}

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
    let arr = std::mem::ManuallyDrop::new(unsafe { JObjectArray::from_raw(raw) });
    let len = env.get_array_length(&*arr)?;
    let mut out = Vec::with_capacity(len as usize);
    for idx in 0..len {
        out.push(env.get_object_array_element(&*arr, idx)?);
    }
    Ok(out)
}

fn ensure_bridge_registered<'local>(env: &mut JNIEnv<'local>) -> Result<JClass<'local>, FabricError> {
    // Keep BRIDGE_META_MARKER alive if and only if dynamic proxies are actually used by the mod.
    let _marker_byte = unsafe { std::ptr::read_volatile(&BRIDGE_META_MARKER[0]) };

    let bridge_internal = format!("{}/NativeBridge", runtime::mod_base_package());
    let cls = env.find_class(&bridge_internal)?;

    if BRIDGE_REGISTERED.get().is_none() {
        let mut methods = vec![NativeMethod {
            name: "invokeNativeClosure".into(),
            sig: "(JLjava/lang/Object;Ljava/lang/reflect/Method;[Ljava/lang/Object;)Ljava/lang/Object;".into(),
            fn_ptr: native_invoke_closure as *mut std::ffi::c_void,
        }];
        let has_drop = env.get_static_method_id(&cls, "nativeDropClosure", "(J)V").is_ok();
        if has_drop {
            methods.push(NativeMethod {
                name: "nativeDropClosure".into(),
                sig: "(J)V".into(),
                fn_ptr: native_drop_closure as *mut std::ffi::c_void,
            });
        } else {
            crate::mappings::debug_log_and_clear_exception(env, "NativeBridge::nativeDropClosure");
        }
        env.register_native_methods(&cls, &methods)?;
        let _ = BRIDGE_REGISTERED.set(true);
    }

    Ok(cls)
}

/// Creates a Java `Proxy` implementing `interface_name` and forwarding invocations to `closure`.
/// On Java 9+, `NativeBridge` registers a `Cleaner` callback that drops the boxed closure via
/// `nativeDropClosure` when the JVM collects the proxy.
pub fn create_dynamic_proxy<'local>(
    env: &mut JNIEnv<'local>,
    interface_name: &str,
    closure: RustEventClosure,
) -> Result<JObject<'local>, FabricError> {
    create_proxy_with_handler(env, interface_name, ClosureHandler::Simple(closure))
}

/// Creates a Java `Proxy` implementing `interface_name` and routing invocations by Java method name.
pub fn create_named_dynamic_proxy<'local>(
    env: &mut JNIEnv<'local>,
    interface_name: &str,
    closure: impl for<'a> FnMut(&mut JNIEnv<'a>, &str, &[JObject<'a>]) -> Result<JObject<'a>, FabricError>
        + Send
        + 'static,
) -> Result<JObject<'local>, FabricError> {
    create_proxy_with_handler(
        env,
        interface_name,
        ClosureHandler::Named(Box::new(closure)),
    )
}

fn create_proxy_with_handler<'local>(
    env: &mut JNIEnv<'local>,
    interface_name: &str,
    handler: ClosureHandler,
) -> Result<JObject<'local>, FabricError> {
    let bridge_cls = ensure_bridge_registered(env)?;
    let thin_ptr = track_handler_ptr(handler);
    let bridge_obj = match env.new_object(&bridge_cls, "(J)V", &[JValue::Long(thin_ptr)]) {
        Ok(obj) => obj,
        Err(e) => {
            reclaim_closure_ptr(thin_ptr);
            return Err(e.into());
        }
    };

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
    method: jobject,
    args_raw: jobjectArray,
) -> jobject {
    panic_guard::catch_and_throw_obj(&mut env, |env| {
        if closure_ptr == 0 {
            return Ok(JObject::null());
        }
        let handler = unsafe { &mut *(closure_ptr as *mut ClosureHandler) };
        let args = extract_jobject_array(env, args_raw)?;
        match handler {
            ClosureHandler::Simple(closure) => closure(env, &args),
            ClosureHandler::Named(closure) => {
                let method_obj = std::mem::ManuallyDrop::new(unsafe { JObject::from_raw(method) });
                let name_obj = env
                    .call_method(&*method_obj, "getName", "()Ljava/lang/String;", &[])?
                    .l()?;
                let name: String = env.get_string(&jni::objects::JString::from(name_obj))?.into();
                closure(env, &name, &args)
            }
        }
    })
}

extern "system" fn native_drop_closure(_env: JNIEnv, _class: JClass, closure_ptr: jlong) {
    panic_guard::catch_unwind_cleanup("NativeBridge.nativeDropClosure", || {
        reclaim_closure_ptr(closure_ptr);
    });
}
