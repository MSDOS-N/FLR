//! Frame-scoped JVM runtime state ([`JvmContext`], [`ModRuntime`]), typed Java wrappers
//! ([`McObject`], [`Borrowed`]), and cross-tick `Send + Sync` object retention
//! ([`GlobalObject`], [`GlobalHandle`]).

use std::collections::HashMap;
use std::marker::PhantomData;
use std::mem::ManuallyDrop;
use std::ops::Deref;
use std::sync::{Arc, OnceLock, RwLock};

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
static DEFAULT_RUNTIME: OnceLock<Arc<ModRuntime>> = OnceLock::new();
static MOD_RUNTIMES: OnceLock<RwLock<HashMap<String, Arc<ModRuntime>>>> = OnceLock::new();

fn class_cache() -> &'static RwLock<HashMap<String, bool>> {
    CLASS_EXISTENCE_CACHE.get_or_init(|| RwLock::new(HashMap::new()))
}

fn runtimes_registry() -> &'static RwLock<HashMap<String, Arc<ModRuntime>>> {
    MOD_RUNTIMES.get_or_init(|| RwLock::new(HashMap::new()))
}

/// Per-mod isolated runtime state holding JVM handle, mod base package, active Fabric environment,
/// Minecraft version, and per-runtime class existence cache.
///
/// Using [`ModRuntime`] avoids relying purely on single-global `OnceLock` state when multiple mod
/// runtimes or reloadable sub-contexts coexist within a process.
pub struct ModRuntime {
    clean_id: String,
    base_pkg: String,
    java_vm: JavaVM,
    env_type: EnvType,
    mc_version: String,
    class_cache: RwLock<HashMap<String, bool>>,
}

impl std::fmt::Debug for ModRuntime {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ModRuntime")
            .field("clean_id", &self.clean_id)
            .field("base_pkg", &self.base_pkg)
            .field("env_type", &self.env_type)
            .field("mc_version", &self.mc_version)
            .finish()
    }
}

impl ModRuntime {
    /// Initializes or retrieves the [`ModRuntime`] associated with `bootstrap_internal`
    /// (e.g. `"dev/fabricrs/mod_my_mod/RustBootstrap"`).
    pub fn init(env: &mut JNIEnv, bootstrap_internal: &str) -> Arc<ModRuntime> {
        let base_pkg = bootstrap_internal
            .rsplit_once('/')
            .map(|(p, _)| p.to_string())
            .unwrap_or_else(|| "dev/fabricrs/runtime".to_string());
        let clean_id = base_pkg
            .rsplit('/')
            .next()
            .and_then(|s| s.strip_prefix("mod_"))
            .unwrap_or(&base_pkg)
            .to_string();

        if let Ok(guard) = runtimes_registry().read()
            && let Some(existing) = guard.get(&clean_id) {
                return Arc::clone(existing);
            }

        let vm = env
            .get_java_vm()
            .expect("Failed to obtain JavaVM handle from JNIEnv");
        let env_type = probe_env_type(env).unwrap_or(EnvType::Server);
        let mc_version = probe_mc_version(env).unwrap_or_else(|| "unknown".to_string());

        let _ = JAVA_VM.set(unsafe { JavaVM::from_raw(vm.get_java_vm_pointer()) }.expect("valid JavaVM"));
        let _ = MOD_BASE_PKG.set(base_pkg.clone());
        let _ = ENV_TYPE.set(env_type);
        let _ = MC_VERSION.set(mc_version.clone());

        let rt = Arc::new(ModRuntime {
            clean_id: clean_id.clone(),
            base_pkg,
            java_vm: vm,
            env_type,
            mc_version,
            class_cache: RwLock::new(HashMap::new()),
        });

        let stored = if let Ok(mut guard) = runtimes_registry().write() {
            Arc::clone(guard.entry(clean_id).or_insert_with(|| Arc::clone(&rt)))
        } else {
            rt
        };
        let _ = DEFAULT_RUNTIME.set(Arc::clone(&stored));
        stored
    }

    pub fn get(clean_id: &str) -> Option<Arc<ModRuntime>> {
        runtimes_registry().read().ok()?.get(clean_id).cloned()
    }

    pub fn default_runtime() -> Option<Arc<ModRuntime>> {
        DEFAULT_RUNTIME.get().cloned()
    }

    pub fn unload(clean_id: &str) -> Option<Arc<ModRuntime>> {
        runtimes_registry().write().ok()?.remove(clean_id)
    }

    pub fn clean_id(&self) -> &str {
        &self.clean_id
    }

    pub fn base_pkg(&self) -> &str {
        &self.base_pkg
    }

    pub fn java_vm(&self) -> &JavaVM {
        &self.java_vm
    }

    pub fn env_type(&self) -> EnvType {
        self.env_type
    }

    pub fn mc_version(&self) -> &str {
        &self.mc_version
    }

    /// Checks and caches class existence in this runtime's local cache.
    pub fn has_class(&self, env: &mut JNIEnv, named_internal: &str) -> bool {
        let key = named_internal.replace('.', "/");
        if let Ok(guard) = self.class_cache.read()
            && let Some(&exists) = guard.get(&key) {
                return exists;
            }
        let mapped = crate::mappings::remap_class(env, &key).into_owned();
        let exists = match env.find_class(&mapped) {
            Ok(_) => true,
            Err(_) => {
                crate::mappings::debug_log_and_clear_exception(
                    env,
                    &format!("ModRuntime::has_class({named_internal})"),
                );
                false
            }
        };
        if let Ok(mut guard) = self.class_cache.write() {
            guard.insert(key, exists);
        }
        exists
    }
}

/// Initializes global & per-mod JVM metadata once from an entrypoint or callback.
pub fn init_mod_runtime(env: &mut JNIEnv, bootstrap_internal: &str) {
    let _ = ModRuntime::init(env, bootstrap_internal);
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

    /// Creates an unwind-safe non-owning [`Borrowed`] wrapper over `&JObject<'local>` without
    /// requiring `unsafe` or manual `std::mem::forget`.
    fn borrow_from<'borrow>(obj: &'borrow JObject<'local>) -> Borrowed<'borrow, 'local, Self> {
        Borrowed::new(obj)
    }
}

/// Unwind-safe, non-owning borrow view of an existing `JObject<'local>` typed as [`McObject`] `T`.
///
/// Holds `ManuallyDrop<T>` bound to the borrow lifetime `'borrow`, so dropping or unwinding after
/// a `?` or `panic!` never frees the caller's JNI local reference.
#[repr(transparent)]
pub struct Borrowed<'borrow, 'local, T: McObject<'local>>(
    ManuallyDrop<T>,
    PhantomData<(&'borrow (), fn() -> &'local ())>,
);

impl<'borrow, 'local, T: McObject<'local>> Borrowed<'borrow, 'local, T> {
    /// Wraps a borrowed `&JObject<'local>` without transferring JNI local-ref ownership.
    pub fn new(obj: &'borrow JObject<'local>) -> Self {
        let wrapped = T::from_jobject(unsafe { JObject::from_raw(obj.as_raw()) });
        Self(ManuallyDrop::new(wrapped), PhantomData)
    }

    /// Re-borrows an outer-frame `&JObject<'outer>` into an inner JNI frame `'local`.
    pub fn from_outer<'outer>(obj: &'borrow JObject<'outer>) -> Self {
        let wrapped = T::from_jobject(unsafe { JObject::from_raw(obj.as_raw()) });
        Self(ManuallyDrop::new(wrapped), PhantomData)
    }

    pub fn into_inner_raw(&self) -> jni::sys::jobject {
        self.0.as_jobject().as_raw()
    }
}

impl<'borrow, 'local, T: McObject<'local>> Deref for Borrowed<'borrow, 'local, T> {
    type Target = T;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl<'borrow, 'local, T: McObject<'local>> AsRef<JObject<'local>> for Borrowed<'borrow, 'local, T> {
    fn as_ref(&self) -> &JObject<'local> {
        self.0.as_ref()
    }
}

impl<'borrow, 'local, T: McObject<'local> + std::fmt::Debug> std::fmt::Debug
    for Borrowed<'borrow, 'local, T>
{
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

/// Frame-scoped JVM execution context providing cached class lookup, local-frame guards,
/// safe [`Borrowed`] views, and ergonomic JNI string/error helpers.
///
/// # Borrow Splitting & Local Frame Pattern
///
/// Because `jni::JNIEnv` enforces `&mut JvmContext<'local>` exclusivity on every JNI call,
/// keep borrowed [`McObject`] wrappers in local variables (or [`Borrowed`] views), extract Rust
/// primitives/structs or [`GlobalObject`] handles when nesting iterations, and wrap large loops in
/// [`JvmContext::with_local_frame`] so temporary JVM objects are released promptly.
pub struct JvmContext<'local> {
    pub env: JNIEnv<'local>,
    runtime: Option<Arc<ModRuntime>>,
}

impl<'local> JvmContext<'local> {
    pub fn from_env(env: JNIEnv<'local>) -> Self {
        Self {
            env,
            runtime: ModRuntime::default_runtime(),
        }
    }

    /// Creates a `JvmContext` explicitly bound to a specific [`ModRuntime`] instance.
    pub fn from_env_with_runtime(env: JNIEnv<'local>, runtime: Arc<ModRuntime>) -> Self {
        Self {
            env,
            runtime: Some(runtime),
        }
    }

    /// Creates a scoped `JvmContext` from a mutable `JNIEnv` borrow inside FFI callbacks.
    pub fn from_env_ref(env: &mut JNIEnv<'local>) -> Self {
        Self {
            env: unsafe { JNIEnv::from_raw(env.get_raw()) }.expect("valid JNIEnv pointer"),
            runtime: ModRuntime::default_runtime(),
        }
    }

    pub fn runtime(&self) -> Option<&Arc<ModRuntime>> {
        self.runtime.as_ref()
    }

    /// Safely wraps an existing `&JObject<'local>` (e.g., macro/event `args[i]`) as `T` without
    /// transferring ownership or risking double-`DeleteLocalRef` on early exit or panic.
    pub fn borrow<'borrow, T: McObject<'local>>(
        &self,
        obj: &'borrow JObject<'local>,
    ) -> Borrowed<'borrow, 'local, T> {
        Borrowed::new(obj)
    }

    /// Borrows an outer-frame [`McObject`] wrapper or `&JObject` into this inner frame without copying.
    pub fn borrow_outer<'borrow, 'outer, T: McObject<'local>>(
        &self,
        obj: &'borrow JObject<'outer>,
    ) -> Borrowed<'borrow, 'local, T> {
        Borrowed::from_outer(obj)
    }

    /// Re-borrows an outer-frame `JObject<'outer>` as an untyped `ManuallyDrop<JObject<'local>>`
    /// valid inside a `with_local_frame` closure.
    pub fn borrow_raw_obj<'borrow, 'outer>(
        &self,
        obj: &'borrow JObject<'outer>,
    ) -> ManuallyDrop<JObject<'local>> {
        ManuallyDrop::new(unsafe { JObject::from_raw(obj.as_raw()) })
    }

    pub fn env_type(&self) -> EnvType {
        self.runtime
            .as_ref()
            .map(|r| r.env_type())
            .unwrap_or_else(current_env_type)
    }

    pub fn is_client(&self) -> bool {
        self.env_type() == EnvType::Client
    }

    pub fn is_server(&self) -> bool {
        self.env_type() == EnvType::Server
    }

    pub fn mc_version(&self) -> &str {
        match &self.runtime {
            Some(r) => r.mc_version(),
            None => current_mc_version(),
        }
    }

    /// Runs `f` inside a pushed JNI local frame so temporary local references are released immediately on return.
    pub fn with_local_frame<R, F>(&mut self, capacity: i32, f: F) -> Result<R, FabricError>
    where
        F: FnOnce(&mut JvmContext<'_>) -> Result<R, FabricError>,
    {
        let rt = self.runtime.clone();
        self.env.with_local_frame(capacity, |inner_env| {
            let mut inner = JvmContext {
                env: unsafe { JNIEnv::from_raw(inner_env.get_raw()) }?,
                runtime: rt.clone(),
            };
            f(&mut inner)
        })
    }

    /// Runs `f` inside a pushed JNI local frame that returns one promoted local `JObject<'local>`
    /// across the frame boundary while freeing all temporary objects allocated inside `f`.
    pub fn with_local_frame_returning_obj<F>(
        &mut self,
        capacity: i32,
        f: F,
    ) -> Result<JObject<'local>, FabricError>
    where
        F: for<'inner> FnOnce(&mut JvmContext<'inner>) -> Result<JObject<'inner>, FabricError>,
    {
        let rt = self.runtime.clone();
        self.env
            .with_local_frame_returning_local::<_, FabricError>(capacity, |inner_env| {
                let mut inner = JvmContext {
                    env: unsafe { JNIEnv::from_raw(inner_env.get_raw()) }?,
                    runtime: rt.clone(),
                };
                f(&mut inner)
            })
    }

    /// Finds a Java class using automatic mapping translation (e.g. `net/minecraft/world/item/Item`).
    pub fn find_class(&mut self, named_internal: &str) -> Result<JClass<'local>, FabricError> {
        crate::jni_cache::find_class_mapped_rich(&mut self.env, named_internal)
    }

    /// Checks (and caches) whether a given named/mapped Java class exists in the active runtime.
    pub fn has_class(&mut self, named_internal: &str) -> bool {
        if let Some(rt) = &self.runtime {
            return rt.has_class(&mut self.env, named_internal);
        }
        let key = named_internal.replace('.', "/");
        if let Ok(guard) = class_cache().read()
            && let Some(&exists) = guard.get(&key) {
                return exists;
            }
        let mapped = crate::mappings::remap_class(&mut self.env, &key).into_owned();
        let exists = match self.env.find_class(&mapped) {
            Ok(_) => true,
            Err(_) => {
                crate::mappings::debug_log_and_clear_exception(
                    &mut self.env,
                    &format!("JvmContext::has_class({named_internal})"),
                );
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
        let jstr = ManuallyDrop::new(JString::from(unsafe { JObject::from_raw(obj.as_raw()) }));
        let rust_str: String = self.env.get_string(&jstr)?.into();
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

    /// Executes `primary` and only invokes `fallback` when `primary` failed due to a missing
    /// Java class/method/field version mismatch rather than a runtime logic exception (`NPE`, `IAE`).
    pub fn call_with_version_fallback<T, F1, F2>(
        &mut self,
        context: &str,
        primary: F1,
        fallback: F2,
    ) -> Result<T, FabricError>
    where
        F1: FnOnce(&mut JvmContext<'local>) -> Result<T, FabricError>,
        F2: FnOnce(&mut JvmContext<'local>) -> Result<T, FabricError>,
    {
        match primary(self) {
            Ok(val) => Ok(val),
            Err(err) => {
                let pending = crate::mappings::describe_and_clear_exception(&mut self.env, context, true);
                let is_mismatch = if let Some(ref msg) = pending {
                    is_linkage_message(msg)
                } else {
                    is_version_mismatch_error(&mut self.env, context, &err)
                };
                if is_mismatch {
                    if crate::mappings::flr_debug_enabled() {
                        eprintln!(
                            "[fabric-rs:debug] version fallback triggered at {context}: {}",
                            pending.as_deref().unwrap_or(&err.to_string())
                        );
                    }
                    fallback(self)
                } else if let Some(msg) = pending {
                    Err(FabricError::JavaException(format!("{context}: {msg}")))
                } else {
                    Err(err)
                }
            }
        }
    }
}

fn is_linkage_message(s: &str) -> bool {
    s.contains("NoSuchMethodError")
        || s.contains("NoSuchFieldError")
        || s.contains("NoClassDefFoundError")
        || s.contains("ClassNotFoundException")
        || s.contains("AbstractMethodError")
        || s.contains("IncompatibleClassChangeError")
}

/// Returns `true` when `err` (or a pending JNI exception) reflects a missing class/member
/// across Minecraft/Fabric versions rather than an application/logic runtime exception.
pub fn is_version_mismatch_error(env: &mut JNIEnv, context: &str, err: &FabricError) -> bool {
    if let Some(ref msg) = crate::mappings::describe_and_clear_exception(env, context, true) {
        return is_linkage_message(msg);
    }
    match err {
        FabricError::Mapping(_) | FabricError::UnsupportedVersion(_) => true,
        FabricError::JavaException(msg) => is_linkage_message(msg),
        FabricError::Jni(jni_err) => {
            let s = jni_err.to_string();
            is_linkage_message(&s) || s.contains("Method not found") || s.contains("Field not found")
        }
        _ => false,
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
