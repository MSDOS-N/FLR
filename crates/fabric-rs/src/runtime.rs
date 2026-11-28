//! Frame-scoped JVM runtime state (`JvmContext`), typed Java wrappers (`McObject`),
//! and cross-tick `Send + Sync` object retention (`GlobalObject`, `GlobalHandle`).

use std::collections::HashMap;
use std::marker::PhantomData;
use std::sync::{OnceLock, RwLock};

use jni::objects::{GlobalRef, JClass, JObject, JString, JValue};
use jni::{JNIEnv, JavaVM};

use crate::error::FabricError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnvType {
    Client,
    Server,
}

static JAVA_VM: OnceLock<JavaVM> = OnceLock::new();
static MOD_BASE_PKG: OnceLock<String> = OnceLock::new();
static ENV_TYPE: OnceLock<EnvType> = OnceLock::new();
static MC_VERSION: OnceLock<String> = OnceLock::new();
static CLASS_EXISTENCE_CACHE: OnceLock<RwLock<HashMap<String, bool>>> = OnceLock::new();

fn class_cache() -> &'static RwLock<HashMap<String, bool>> {
    CLASS_EXISTENCE_CACHE.get_or_init(|| RwLock::new(HashMap::new()))
}

/// Initializes global JVM & Fabric Loader metadata once from an entrypoint or callback.
pub fn init_mod_runtime(env: &mut JNIEnv, bootstrap_internal: &str) {
    let _ = JAVA_VM.get_or_init(|| {
        env.get_java_vm()
            .expect("Failed to obtain JavaVM handle from JNIEnv")
    });

    if let Some(pkg) = bootstrap_internal.rsplit_once('/').map(|(p, _)| p.to_string()) {
        let _ = MOD_BASE_PKG.set(pkg);
    }

    let _ = ENV_TYPE.get_or_init(|| probe_env_type(env).unwrap_or(EnvType::Server));
    let _ = MC_VERSION.get_or_init(|| probe_mc_version(env).unwrap_or_else(|| "unknown".to_string()));
}

pub fn java_vm() -> Option<&'static JavaVM> {
    JAVA_VM.get()
}

pub fn mod_base_package() -> &'static str {
    MOD_BASE_PKG
        .get()
        .map(String::as_str)
        .unwrap_or("dev/fabricrs/runtime")
}

pub fn current_env_type() -> EnvType {
    *ENV_TYPE.get().unwrap_or(&EnvType::Server)
}

pub fn current_mc_version() -> &'static str {
    MC_VERSION.get().map(String::as_str).unwrap_or("unknown")
}

fn probe_env_type(env: &mut JNIEnv) -> Option<EnvType> {
    let fl_cls = env.find_class("net/fabricmc/loader/api/FabricLoader").ok()?;
    let loader = env
        .call_static_method(
            fl_cls,
            "getInstance",
            "()Lnet/fabricmc/loader/api/FabricLoader;",
            &[],
        )
        .ok()?
        .l()
        .ok()?;
    let env_enum = env
        .call_method(
            &loader,
            "getEnvironmentType",
            "()Lnet/fabricmc/api/EnvType;",
            &[],
        )
        .ok()?
        .l()
        .ok()?;
    let name_obj = env
        .call_method(&env_enum, "name", "()Ljava/lang/String;", &[])
        .ok()?
        .l()
        .ok()?;
    let name_jstr = JString::from(name_obj);
    let name: String = env.get_string(&name_jstr).ok()?.into();
    if name == "CLIENT" {
        Some(EnvType::Client)
    } else {
        Some(EnvType::Server)
    }
}

fn probe_mc_version(env: &mut JNIEnv) -> Option<String> {
    let fl_cls = env.find_class("net/fabricmc/loader/api/FabricLoader").ok()?;
    let loader = env
        .call_static_method(
            fl_cls,
            "getInstance",
            "()Lnet/fabricmc/loader/api/FabricLoader;",
            &[],
        )
        .ok()?
        .l()
        .ok()?;
    let mc_id = env.new_string("minecraft").ok()?;
    let opt = env
        .call_method(
            &loader,
            "getModContainer",
            "(Ljava/lang/String;)Ljava/util/Optional;",
            &[JValue::Object(&mc_id.into())],
        )
        .ok()?
        .l()
        .ok()?;
    let present = env
        .call_method(&opt, "isPresent", "()Z", &[])
        .ok()?
        .z()
        .ok()?;
    if !present {
        return None;
    }
    let container = env
        .call_method(&opt, "get", "()Ljava/lang/Object;", &[])
        .ok()?
        .l()
        .ok()?;
    let meta = env
        .call_method(
            &container,
            "getMetadata",
            "()Lnet/fabricmc/loader/api/metadata/ModMetadata;",
            &[],
        )
        .ok()?
        .l()
        .ok()?;
    let ver_obj = env
        .call_method(
            &meta,
            "getVersion",
            "()Lnet/fabricmc/loader/api/Version;",
            &[],
        )
        .ok()?
        .l()
        .ok()?;
    let friendly = env
        .call_method(&ver_obj, "getFriendlyString", "()Ljava/lang/String;", &[])
        .ok()?
        .l()
        .ok()?;
    let jstr = JString::from(friendly);
    env.get_string(&jstr).ok().map(Into::into)
}

/// Trait implemented by all strongly-typed Minecraft and Fabric JVM object wrappers.
pub trait McObject<'local>: AsRef<JObject<'local>> + Sized {
    const JAVA_CLASS: &'static str;

    fn from_jobject(obj: JObject<'local>) -> Self;

    fn as_jobject(&self) -> &JObject<'local> {
        self.as_ref()
    }
}

/// Frame-scoped JVM execution context providing cached class lookup, local-frame guards,
/// and ergonomic JNI string/error helpers.
pub struct JvmContext<'local> {
    pub env: JNIEnv<'local>,
}

impl<'local> JvmContext<'local> {
    pub fn from_env(env: JNIEnv<'local>) -> Self {
        Self { env }
    }

    /// Creates a scoped `JvmContext` from a mutable `JNIEnv` borrow inside FFI callbacks.
    pub fn from_env_ref(env: &mut JNIEnv<'local>) -> Self {
        Self {
            env: unsafe { JNIEnv::from_raw(env.get_raw()) }.expect("valid JNIEnv pointer"),
        }
    }

    pub fn env_type(&self) -> EnvType {
        current_env_type()
    }

    pub fn is_client(&self) -> bool {
        self.env_type() == EnvType::Client
    }

    pub fn is_server(&self) -> bool {
        self.env_type() == EnvType::Server
    }

    pub fn mc_version(&self) -> &'static str {
        current_mc_version()
    }

    /// Runs `f` inside a pushed JNI local frame so temporary local references are released immediately on return.
    pub fn with_local_frame<R, F>(&mut self, capacity: i32, f: F) -> Result<R, FabricError>
    where
        F: FnOnce(&mut JvmContext<'_>) -> Result<R, FabricError>,
    {
        self.env.with_local_frame(capacity, |inner_env| {
            let mut inner = JvmContext {
                env: unsafe { JNIEnv::from_raw(inner_env.get_raw()) }?,
            };
            f(&mut inner)
        })
    }

    /// Finds a Java class using automatic mapping translation (e.g. `net/minecraft/world/item/Item`).
    pub fn find_class(&mut self, named_internal: &str) -> Result<JClass<'local>, FabricError> {
        crate::jni_cache::find_class_mapped(&mut self.env, named_internal).map_err(Into::into)
    }

    /// Checks (and caches) whether a given named/mapped Java class exists in the active runtime.
    pub fn has_class(&mut self, named_internal: &str) -> bool {
        let key = named_internal.replace('.', "/");
        if let Ok(guard) = class_cache().read() {
            if let Some(&exists) = guard.get(&key) {
                return exists;
            }
        }
        let mapped = crate::mappings::remap_class(&mut self.env, &key).into_owned();
        let exists = match self.env.find_class(&mapped) {
            Ok(_) => true,
            Err(_) => {
                let _ = self.env.exception_clear();
                false
            }
        };
        if let Ok(mut guard) = class_cache().write() {
            guard.insert(key, exists);
        }
        exists
    }

    pub fn new_string(&mut self, s: &str) -> Result<JString<'local>, FabricError> {
        self.env.new_string(s).map_err(Into::into)
    }

    pub fn get_string(&mut self, obj: &JObject<'local>) -> Result<String, FabricError> {
        if obj.is_null() {
            return Err(FabricError::InvalidArgument("Null Java String".to_string()));
        }
        let jstr = JString::from(unsafe { JObject::from_raw(obj.as_raw()) });
        let rust_str: String = self.env.get_string(&jstr)?.into();
        std::mem::forget(jstr);
        Ok(rust_str)
    }

    pub fn call_to_string(&mut self, obj: &JObject<'local>) -> Result<String, FabricError> {
        if obj.is_null() {
            return Ok("null".to_string());
        }
        let res = self
            .env
            .call_method(obj, "toString", "()Ljava/lang/String;", &[])?
            .l()?;
        let jstr = JString::from(res);
        Ok(self.env.get_string(&jstr)?.into())
    }

    /// Promotes any wrapped Java object (`McObject` or `JObject`) into a `'static` thread-safe `GlobalObject`.
    pub fn persist<O: AsRef<JObject<'local>>>(&self, obj: &O) -> Result<GlobalObject, FabricError> {
        GlobalObject::from_jobject(&self.env, obj.as_ref())
    }

    /// Promotes any raw `JObject` into a `GlobalRef`.
    pub fn persist_raw(&self, obj: &JObject<'local>) -> Result<GlobalRef, FabricError> {
        self.env.new_global_ref(obj).map_err(Into::into)
    }
}

/// Thread-safe, `'static` RAII `GlobalRef` wrapper for storing Minecraft/Fabric JVM objects across ticks.
#[derive(Debug, Clone)]
pub struct GlobalObject {
    global: GlobalRef,
}

unsafe impl Send for GlobalObject {}
unsafe impl Sync for GlobalObject {}

impl GlobalObject {
    pub fn from_jobject(env: &JNIEnv<'_>, obj: &JObject<'_>) -> Result<Self, FabricError> {
        let global = env.new_global_ref(obj)?;
        Ok(Self { global })
    }

    pub fn as_obj(&self) -> &JObject<'static> {
        self.global.as_obj()
    }

    pub fn as_global_ref(&self) -> &GlobalRef {
        &self.global
    }

    /// Borrows a scoped strongly-typed `McObject<'a>` local wrapper from this global handle.
    pub fn borrow<'a, T: McObject<'a>>(&self, ctx: &mut JvmContext<'a>) -> Result<T, FabricError> {
        let local = ctx.env.new_local_ref(self.global.as_obj())?;
        Ok(T::from_jobject(local))
    }
}

/// Typed RAII `GlobalRef` wrapper when `T` is `'static`.
#[derive(Debug)]
pub struct GlobalHandle<T> {
    global: GlobalRef,
    _marker: PhantomData<T>,
}

unsafe impl<T> Send for GlobalHandle<T> {}
unsafe impl<T> Sync for GlobalHandle<T> {}

impl<T> Clone for GlobalHandle<T> {
    fn clone(&self) -> Self {
        Self {
            global: self.global.clone(),
            _marker: PhantomData,
        }
    }
}

impl<T> GlobalHandle<T> {
    pub fn from_jobject(env: &JNIEnv<'_>, obj: &JObject<'_>) -> Result<Self, FabricError> {
        let global = env.new_global_ref(obj)?;
        Ok(Self {
            global,
            _marker: PhantomData,
        })
    }

    pub fn as_obj(&self) -> &JObject<'static> {
        self.global.as_obj()
    }

    pub fn as_global_ref(&self) -> &GlobalRef {
        &self.global
    }
}

impl<'local, T: McObject<'local>> GlobalHandle<T> {
    pub fn borrow(&self, ctx: &mut JvmContext<'local>) -> Result<T, FabricError> {
        let local = ctx.env.new_local_ref(self.global.as_obj())?;
        Ok(T::from_jobject(local))
    }
}
