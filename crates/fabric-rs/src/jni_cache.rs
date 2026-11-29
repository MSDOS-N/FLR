//! Lock-free `OnceLock` JNI caches for Java classes, methods, static methods, and fields
//! with automatic Intermediary/named runtime remapping.

use std::sync::OnceLock;

use jni::objects::{GlobalRef, JClass, JFieldID, JMethodID, JObject, JStaticFieldID, JStaticMethodID, JValue, JValueOwned};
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
        let cls = find_class_mapped(env, class_name)?;
        let global = env.new_global_ref(cls)?;
        let _ = cell.set(CachedClass(global));
        Ok(&cell.get().unwrap().0)
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct CachedMethodId(pub usize);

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
        let cls = find_class_mapped(env, class_name)?;
        let id = env.get_method_id(&cls, &*mapped_method, &mapped_desc)?;
        let cached = CachedMethodId(id.into_raw() as usize);
        let _ = cell.set(cached);
        Ok(cached)
    }

    pub fn as_jmethod_id(self) -> JMethodID {
        unsafe { JMethodID::from_raw(self.0 as jmethodID) }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct CachedStaticMethodId(pub usize);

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
        let cls = find_class_mapped(env, class_name)?;
        let id = env.get_static_method_id(&cls, &*mapped_method, &mapped_desc)?;
        let cached = CachedStaticMethodId(id.into_raw() as usize);
        let _ = cell.set(cached);
        Ok(cached)
    }

    pub fn as_jstatic_method_id(self) -> JStaticMethodID {
        unsafe { JStaticMethodID::from_raw(self.0 as jmethodID) }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct CachedFieldId(pub usize);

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
        let cls = find_class_mapped(env, class_name)?;
        let id = env.get_field_id(&cls, &*mapped_field, &mapped_desc)?;
        let cached = CachedFieldId(id.into_raw() as usize);
        let _ = cell.set(cached);
        Ok(cached)
    }

    pub fn as_jfield_id(self) -> JFieldID {
        unsafe { JFieldID::from_raw(self.0 as jfieldID) }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct CachedStaticFieldId(pub usize);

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
        let cls = find_class_mapped(env, class_name)?;
        let id = env.get_static_field_id(&cls, &*mapped_field, &mapped_desc)?;
        let cached = CachedStaticFieldId(id.into_raw() as usize);
        let _ = cell.set(cached);
        Ok(cached)
    }

    pub fn as_jstatic_field_id(self) -> JStaticFieldID {
        unsafe { JStaticFieldID::from_raw(self.0 as jfieldID) }
    }
}

pub fn find_class_mapped<'local>(
    env: &mut JNIEnv<'local>,
    named_internal: &str,
) -> Result<JClass<'local>, jni::errors::Error> {
    let mapped = crate::mappings::remap_class(env, named_internal).into_owned();
    env.find_class(&mapped)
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
    let cls = find_class_mapped(env, class_name)?;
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
    let cls = find_class_mapped(env, class_name)?;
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
    let cls = find_class_mapped(env, class_name)?;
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
            .and_then(|c| Ok(env.get_method_id(&c, &*mapped, &mapped_desc)?))
            .is_ok();
        if !ok {
            let _ = env.exception_clear();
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
            .and_then(|c| Ok(env.get_static_method_id(&c, &*mapped, &mapped_desc)?))
            .is_ok();
        if !ok {
            let _ = env.exception_clear();
        }
        ok
    })
}
