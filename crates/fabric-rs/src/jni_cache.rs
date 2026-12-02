//! Lock-free `OnceLock` JNI caches for Java classes, methods, static methods, and fields
//! with automatic Intermediary/named runtime remapping.
//!
//! Every cached `jmethodID` / `jfieldID` holds a static reference to a [`CachedClass`] `GlobalRef`
//! for its declaring class so cached member IDs remain valid against JVM class unloading.

use std::collections::HashMap;
use std::sync::{OnceLock, RwLock};

use jni::objects::{
    GlobalRef, JClass, JFieldID, JMethodID, JObject, JStaticFieldID, JStaticMethodID, JValue,
    JValueOwned,
};
use jni::signature::ReturnType;
use jni::sys::{jfieldID, jmethodID, jvalue};
use jni::JNIEnv;

use crate::error::FabricError;

#[derive(Debug)]
pub struct CachedClass(GlobalRef);

unsafe impl Send for CachedClass {}
unsafe impl Sync for CachedClass {}

impl CachedClass {
    pub fn get_or_resolve<'local>(
        cell: &'static OnceLock<CachedClass>,
        env: &mut JNIEnv<'local>,
        class_name: &str,
    ) -> Result<&'static GlobalRef, FabricError> {
        if let Some(c) = cell.get() {
            return Ok(&c.0);
        }
        let cls = find_class_mapped_rich(env, class_name)?;
        let global = env.new_global_ref(cls)?;
        let _ = cell.set(CachedClass(global));
        Ok(&cell.get().unwrap().0)
    }

    pub fn as_global_ref(&self) -> &GlobalRef {
        &self.0
    }
}

static CLASS_PIN_CACHE: OnceLock<RwLock<HashMap<String, &'static CachedClass>>> = OnceLock::new();

fn class_pin_cache() -> &'static RwLock<HashMap<String, &'static CachedClass>> {
    CLASS_PIN_CACHE.get_or_init(|| RwLock::new(HashMap::new()))
}

fn mapping_diag_context(env: &mut JNIEnv, class_name: &str, mapped: &str) -> String {
    let inter = crate::mappings::is_intermediary(env);
    let (loaded, cls_count) = crate::mappings::mappings_stats();
    format!(
        "requested='{class_name}', remapped='{mapped}', is_intermediary={inter}, mappings_loaded={loaded} ({cls_count} classes)"
    )
}

#[allow(clippy::too_many_arguments)]
fn format_member_lookup_error(
    env: &mut JNIEnv,
    kind: &str,
    class_name: &str,
    mapped_class: &str,
    member_name: &str,
    mapped_member: &str,
    desc: &str,
    mapped_desc: &str,
) -> FabricError {
    let reason = crate::mappings::describe_and_clear_exception(env, kind, true)
        .unwrap_or_else(|| "JVM returned lookup error".to_string());
    let ctx = mapping_diag_context(env, class_name, mapped_class);
    let is_inter = crate::mappings::is_intermediary(env);
    let msg = format!(
        "Failed to resolve {kind} '{member_name}' {desc} on '{class_name}' -> mapped member '{mapped_member}' {mapped_desc} ({ctx}): {reason}"
    );
    if is_inter {
        FabricError::Mapping(msg)
    } else {
        FabricError::UnsupportedVersion(msg)
    }
}

/// Pins a `GlobalRef` for `class_name` in a process-level cache so cached member IDs never
/// outlive their defining `JClass`.
fn pin_class_global(
    env: &mut JNIEnv,
    class_name: &str,
) -> Result<(&'static CachedClass, String), FabricError> {
    let mapped = crate::mappings::remap_class(env, class_name).into_owned();
    if let Ok(guard) = class_pin_cache().read()
        && let Some(&cached) = guard.get(&mapped) {
            return Ok((cached, mapped));
        }
    let jcls = match env.find_class(&mapped) {
        Ok(c) => c,
        Err(_) => {
            let reason = crate::mappings::describe_and_clear_exception(env, "find_class", true)
                .unwrap_or_else(|| "ClassNotFoundException".to_string());
            let ctx = mapping_diag_context(env, class_name, &mapped);
            return Err(FabricError::Mapping(format!(
                "Class lookup failed ({ctx}): {reason}"
            )));
        }
    };
    let global = env.new_global_ref(jcls)?;
    let pinned: &'static CachedClass = {
        let mut guard = class_pin_cache()
            .write()
            .map_err(|_| FabricError::Internal("CLASS_PIN_CACHE lock poisoned".to_string()))?;
        if let Some(&existing) = guard.get(&mapped) {
            existing
        } else {
            let leaked: &'static CachedClass = Box::leak(Box::new(CachedClass(global)));
            guard.insert(mapped.clone(), leaked);
            leaked
        }
    };
    Ok((pinned, mapped))
}

#[derive(Copy, Clone, Debug)]
pub struct CachedMethodId {
    id: usize,
    _owner_class: Option<&'static CachedClass>,
}

unsafe impl Send for CachedMethodId {}
unsafe impl Sync for CachedMethodId {}

impl CachedMethodId {
    pub fn get_or_resolve(
        cell: &'static OnceLock<CachedMethodId>,
        env: &mut JNIEnv,
        class_name: &str,
        method_name: &str,
        descriptor: &str,
    ) -> Result<CachedMethodId, FabricError> {
        if let Some(&id) = cell.get() {
            return Ok(id);
        }
        let mapped_method = crate::mappings::remap_method(env, class_name, method_name, descriptor);
        let mapped_desc = crate::mappings::remap_descriptor(env, descriptor);
        let (owner, mapped_cls) = pin_class_global(env, class_name)?;
        let cls_obj = owner.0.as_obj();
        let jcls = JClass::from(unsafe { JObject::from_raw(cls_obj.as_raw()) });
        let res = env.get_method_id(&jcls, &*mapped_method, &mapped_desc);
        let id = res.map_err(|_| {
            format_member_lookup_error(
                env,
                "method",
                class_name,
                &mapped_cls,
                method_name,
                &mapped_method,
                descriptor,
                &mapped_desc,
            )
        })?;
        let cached = CachedMethodId {
            id: id.into_raw() as usize,
            _owner_class: Some(owner),
        };
        let _ = cell.set(cached);
        Ok(cached)
    }

    /// Resolves and caches an optional version-specific method (`None` cleanly if absent on this MC version).
    pub fn try_get_or_resolve(
        cell: &'static OnceLock<Option<CachedMethodId>>,
        env: &mut JNIEnv,
        class_name: &str,
        method_name: &str,
        descriptor: &str,
    ) -> Option<CachedMethodId> {
        *cell.get_or_init(|| {
            match Self::try_resolve_unpinned_cell(env, class_name, method_name, descriptor) {
                Ok(v) => Some(v),
                Err(_) => {
                    crate::mappings::debug_log_and_clear_exception(
                        env,
                        &format!("optional method {class_name}.{method_name}{descriptor}"),
                    );
                    None
                }
            }
        })
    }

    fn try_resolve_unpinned_cell(
        env: &mut JNIEnv,
        class_name: &str,
        method_name: &str,
        descriptor: &str,
    ) -> Result<CachedMethodId, FabricError> {
        let mapped_method = crate::mappings::remap_method(env, class_name, method_name, descriptor);
        let mapped_desc = crate::mappings::remap_descriptor(env, descriptor);
        let (owner, mapped_cls) = pin_class_global(env, class_name)?;
        let jcls = JClass::from(unsafe { JObject::from_raw(owner.0.as_obj().as_raw()) });
        let res = env.get_method_id(&jcls, &*mapped_method, &mapped_desc);
        let id = res.map_err(|_| {
            format_member_lookup_error(
                env,
                "method",
                class_name,
                &mapped_cls,
                method_name,
                &mapped_method,
                descriptor,
                &mapped_desc,
            )
        })?;
        Ok(CachedMethodId {
            id: id.into_raw() as usize,
            _owner_class: Some(owner),
        })
    }

    pub fn as_jmethod_id(self) -> JMethodID {
        unsafe { JMethodID::from_raw(self.id as jmethodID) }
    }
}

#[derive(Copy, Clone, Debug)]
pub struct CachedStaticMethodId {
    id: usize,
    _owner_class: Option<&'static CachedClass>,
}

unsafe impl Send for CachedStaticMethodId {}
unsafe impl Sync for CachedStaticMethodId {}

impl CachedStaticMethodId {
    pub fn get_or_resolve(
        cell: &'static OnceLock<CachedStaticMethodId>,
        env: &mut JNIEnv,
        class_name: &str,
        method_name: &str,
        descriptor: &str,
    ) -> Result<CachedStaticMethodId, FabricError> {
        if let Some(&id) = cell.get() {
            return Ok(id);
        }
        let mapped_method = crate::mappings::remap_method(env, class_name, method_name, descriptor);
        let mapped_desc = crate::mappings::remap_descriptor(env, descriptor);
        let (owner, mapped_cls) = pin_class_global(env, class_name)?;
        let jcls = JClass::from(unsafe { JObject::from_raw(owner.0.as_obj().as_raw()) });
        let res = env.get_static_method_id(&jcls, &*mapped_method, &mapped_desc);
        let id = res.map_err(|_| {
            format_member_lookup_error(
                env,
                "static method",
                class_name,
                &mapped_cls,
                method_name,
                &mapped_method,
                descriptor,
                &mapped_desc,
            )
        })?;
        let cached = CachedStaticMethodId {
            id: id.into_raw() as usize,
            _owner_class: Some(owner),
        };
        let _ = cell.set(cached);
        Ok(cached)
    }

    pub fn as_jstatic_method_id(self) -> JStaticMethodID {
        unsafe { JStaticMethodID::from_raw(self.id as jmethodID) }
    }
}

#[derive(Copy, Clone, Debug)]
pub struct CachedFieldId {
    id: usize,
    _owner_class: Option<&'static CachedClass>,
}

unsafe impl Send for CachedFieldId {}
unsafe impl Sync for CachedFieldId {}

impl CachedFieldId {
    pub fn get_or_resolve(
        cell: &'static OnceLock<CachedFieldId>,
        env: &mut JNIEnv,
        class_name: &str,
        field_name: &str,
        descriptor: &str,
    ) -> Result<CachedFieldId, FabricError> {
        if let Some(&id) = cell.get() {
            return Ok(id);
        }
        let mapped_field = crate::mappings::remap_field(env, class_name, field_name, descriptor);
        let mapped_desc = crate::mappings::remap_descriptor(env, descriptor);
        let (owner, mapped_cls) = pin_class_global(env, class_name)?;
        let jcls = JClass::from(unsafe { JObject::from_raw(owner.0.as_obj().as_raw()) });
        let res = env.get_field_id(&jcls, &*mapped_field, &mapped_desc);
        let id = res.map_err(|_| {
            format_member_lookup_error(
                env,
                "field",
                class_name,
                &mapped_cls,
                field_name,
                &mapped_field,
                descriptor,
                &mapped_desc,
            )
        })?;
        let cached = CachedFieldId {
            id: id.into_raw() as usize,
            _owner_class: Some(owner),
        };
        let _ = cell.set(cached);
        Ok(cached)
    }

    pub fn as_jfield_id(self) -> JFieldID {
        unsafe { JFieldID::from_raw(self.id as jfieldID) }
    }
}

#[derive(Copy, Clone, Debug)]
pub struct CachedStaticFieldId {
    id: usize,
    _owner_class: Option<&'static CachedClass>,
}

unsafe impl Send for CachedStaticFieldId {}
unsafe impl Sync for CachedStaticFieldId {}

impl CachedStaticFieldId {
    pub fn get_or_resolve(
        cell: &'static OnceLock<CachedStaticFieldId>,
        env: &mut JNIEnv,
        class_name: &str,
        field_name: &str,
        descriptor: &str,
    ) -> Result<CachedStaticFieldId, FabricError> {
        if let Some(&id) = cell.get() {
            return Ok(id);
        }
        let mapped_field = crate::mappings::remap_field(env, class_name, field_name, descriptor);
        let mapped_desc = crate::mappings::remap_descriptor(env, descriptor);
        let (owner, mapped_cls) = pin_class_global(env, class_name)?;
        let jcls = JClass::from(unsafe { JObject::from_raw(owner.0.as_obj().as_raw()) });
        let res = env.get_static_field_id(&jcls, &*mapped_field, &mapped_desc);
        let id = res.map_err(|_| {
            format_member_lookup_error(
                env,
                "static field",
                class_name,
                &mapped_cls,
                field_name,
                &mapped_field,
                descriptor,
                &mapped_desc,
            )
        })?;
        let cached = CachedStaticFieldId {
            id: id.into_raw() as usize,
            _owner_class: Some(owner),
        };
        let _ = cell.set(cached);
        Ok(cached)
    }

    pub fn as_jstatic_field_id(self) -> JStaticFieldID {
        unsafe { JStaticFieldID::from_raw(self.id as jfieldID) }
    }
}

pub fn find_class_mapped<'local>(
    env: &mut JNIEnv<'local>,
    named_internal: &str,
) -> Result<JClass<'local>, jni::errors::Error> {
    let mapped = crate::mappings::remap_class(env, named_internal).into_owned();
    env.find_class(&mapped)
}

/// Like [`find_class_mapped`], but returns structured [`FabricError`] diagnostics containing
/// requested name, Intermediary target, and mapping table status on failure.
pub fn find_class_mapped_rich<'local>(
    env: &mut JNIEnv<'local>,
    named_internal: &str,
) -> Result<JClass<'local>, FabricError> {
    let mapped = crate::mappings::remap_class(env, named_internal).into_owned();
    match env.find_class(&mapped) {
        Ok(c) => Ok(c),
        Err(_) => {
            let reason = crate::mappings::describe_and_clear_exception(env, "find_class", true)
                .unwrap_or_else(|| "ClassNotFoundException".to_string());
            let ctx = mapping_diag_context(env, named_internal, &mapped);
            Err(FabricError::Mapping(format!(
                "Failed to resolve Java class ({ctx}): {reason}"
            )))
        }
    }
}

fn parse_return_type(desc: &str) -> Result<ReturnType, FabricError> {
    let ret = desc
        .rsplit_once(')')
        .map(|(_, r)| r)
        .unwrap_or(desc);
    match ret.chars().next() {
        Some('V') => Ok(ReturnType::Primitive(jni::signature::Primitive::Void)),
        Some('Z') => Ok(ReturnType::Primitive(jni::signature::Primitive::Boolean)),
        Some('B') => Ok(ReturnType::Primitive(jni::signature::Primitive::Byte)),
        Some('C') => Ok(ReturnType::Primitive(jni::signature::Primitive::Char)),
        Some('S') => Ok(ReturnType::Primitive(jni::signature::Primitive::Short)),
        Some('I') => Ok(ReturnType::Primitive(jni::signature::Primitive::Int)),
        Some('J') => Ok(ReturnType::Primitive(jni::signature::Primitive::Long)),
        Some('F') => Ok(ReturnType::Primitive(jni::signature::Primitive::Float)),
        Some('D') => Ok(ReturnType::Primitive(jni::signature::Primitive::Double)),
        Some('L') => Ok(ReturnType::Object),
        Some('[') => Ok(ReturnType::Array),
        _ => Err(FabricError::InvalidArgument(format!("Invalid JVM descriptor '{desc}'"))),
    }
}

pub fn new_object_cached<'local>(
    cell: &'static OnceLock<CachedMethodId>,
    env: &mut JNIEnv<'local>,
    class_name: &str,
    descriptor: &str,
    args: &[JValue],
) -> Result<JObject<'local>, FabricError> {
    let mid = CachedMethodId::get_or_resolve(cell, env, class_name, "<init>", descriptor)?;
    let cls = find_class_mapped_rich(env, class_name)?;
    let raw_args: Vec<jvalue> = args.iter().map(|v| v.as_jni()).collect();
    unsafe { env.new_object_unchecked(&cls, mid.as_jmethod_id(), &raw_args) }.map_err(Into::into)
}

pub fn call_method_cached<'local>(
    cell: &'static OnceLock<CachedMethodId>,
    env: &mut JNIEnv<'local>,
    obj: &JObject<'local>,
    class_name: &str,
    method_name: &str,
    descriptor: &str,
    args: &[JValue],
) -> Result<JValueOwned<'local>, FabricError> {
    let mid = CachedMethodId::get_or_resolve(cell, env, class_name, method_name, descriptor)?;
    let ret = parse_return_type(descriptor)?;
    let raw_args: Vec<jvalue> = args.iter().map(|v| v.as_jni()).collect();
    unsafe { env.call_method_unchecked(obj, mid.as_jmethod_id(), ret, &raw_args) }.map_err(Into::into)
}

pub fn call_static_method_cached<'local>(
    cell: &'static OnceLock<CachedStaticMethodId>,
    env: &mut JNIEnv<'local>,
    class_name: &str,
    method_name: &str,
    descriptor: &str,
    args: &[JValue],
) -> Result<JValueOwned<'local>, FabricError> {
    let mid = CachedStaticMethodId::get_or_resolve(cell, env, class_name, method_name, descriptor)?;
    let cls = find_class_mapped_rich(env, class_name)?;
    let ret = parse_return_type(descriptor)?;
    let raw_args: Vec<jvalue> = args.iter().map(|v| v.as_jni()).collect();
    unsafe { env.call_static_method_unchecked(&cls, mid.as_jstatic_method_id(), ret, &raw_args) }
        .map_err(Into::into)
}

pub fn get_field_cached<'local>(
    cell: &'static OnceLock<CachedFieldId>,
    env: &mut JNIEnv<'local>,
    obj: &JObject<'local>,
    class_name: &str,
    field_name: &str,
    descriptor: &str,
) -> Result<JValueOwned<'local>, FabricError> {
    let fid = CachedFieldId::get_or_resolve(cell, env, class_name, field_name, descriptor)?;
    let fty = parse_return_type(descriptor)?;
    env.get_field_unchecked(obj, fid.as_jfield_id(), fty).map_err(Into::into)
}

pub fn get_static_field_cached<'local>(
    cell: &'static OnceLock<CachedStaticFieldId>,
    env: &mut JNIEnv<'local>,
    class_name: &str,
    field_name: &str,
    descriptor: &str,
) -> Result<JValueOwned<'local>, FabricError> {
    let fid = CachedStaticFieldId::get_or_resolve(cell, env, class_name, field_name, descriptor)?;
    let cls = find_class_mapped_rich(env, class_name)?;
    let fty: jni::signature::JavaType = descriptor.parse()?;
    env.get_static_field_unchecked(&cls, fid.as_jstatic_field_id(), fty)
        .map_err(Into::into)
}

/// Checks (and caches in a `OnceLock`) whether a mapped instance method exists on `class_name`.
pub fn has_method_cached(
    cell: &'static OnceLock<bool>,
    env: &mut JNIEnv<'_>,
    class_name: &str,
    method_name: &str,
    descriptor: &str,
) -> bool {
    *cell.get_or_init(|| {
        let mapped = crate::mappings::remap_method(env, class_name, method_name, descriptor);
        let mapped_desc = crate::mappings::remap_descriptor(env, descriptor);
        let ok = find_class_mapped(env, class_name)
            .and_then(|c| env.get_method_id(&c, &*mapped, &mapped_desc))
            .is_ok();
        if !ok {
            crate::mappings::debug_log_and_clear_exception(
                env,
                &format!("has_method_cached({class_name}.{method_name})"),
            );
        }
        ok
    })
}

/// Checks (and caches in a `OnceLock`) whether a mapped static method exists on `class_name`.
pub fn has_static_method_cached(
    cell: &'static OnceLock<bool>,
    env: &mut JNIEnv<'_>,
    class_name: &str,
    method_name: &str,
    descriptor: &str,
) -> bool {
    *cell.get_or_init(|| {
        let mapped = crate::mappings::remap_method(env, class_name, method_name, descriptor);
        let mapped_desc = crate::mappings::remap_descriptor(env, descriptor);
        let ok = find_class_mapped(env, class_name)
            .and_then(|c| env.get_static_method_id(&c, &*mapped, &mapped_desc))
            .is_ok();
        if !ok {
            crate::mappings::debug_log_and_clear_exception(
                env,
                &format!("has_static_method_cached({class_name}.{method_name})"),
            );
        }
        ok
    })
}
