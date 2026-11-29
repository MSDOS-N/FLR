//! Runtime detection and remapping between unobfuscated (`26.x+`) and Intermediary (`<= 1.21.11`)
//! Minecraft namespaces via tree-shaken `fabric_rs_mappings.bin` (`FLRMAP02`).

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::{OnceLock, RwLock};

pub use fabric_rs_core::compact_mappings::{CompactMappings, MAPPINGS_BIN_MAGIC};
use fabric_rs_core::descriptor::remap_descriptor as core_remap_desc;
use fabric_rs_core::tiny::TinyMappings;
use jni::objects::{JByteArray, JObject, JString, JValue};
use jni::JNIEnv;

static MAPPINGS: OnceLock<CompactMappings> = OnceLock::new();
static IS_INTERMEDIARY: OnceLock<bool> = OnceLock::new();
static DYNAMIC_CACHE: OnceLock<RwLock<HashMap<String, String>>> = OnceLock::new();

fn dynamic_cache() -> &'static RwLock<HashMap<String, String>> {
    DYNAMIC_CACHE.get_or_init(|| RwLock::new(HashMap::new()))
}

pub fn init_mappings_from_bytes(bytes: &[u8]) -> Result<(), String> {
    let compact = CompactMappings::decode(bytes)?;
    let _ = MAPPINGS.set(compact);
    Ok(())
}

fn try_load_from_classloader(env: &mut JNIEnv) -> Option<CompactMappings> {
    let thread_cls = env.find_class("java/lang/Thread").ok()?;
    let current = env
        .call_static_method(thread_cls, "currentThread", "()Ljava/lang/Thread;", &[])
        .ok()?
        .l()
        .ok()?;
    let cl = env
        .call_method(&current, "getContextClassLoader", "()Ljava/lang/ClassLoader;", &[])
        .ok()?
        .l()
        .ok()?;
    if cl.is_null() {
        return None;
    }
    let res_name = env.new_string("fabric_rs_mappings.bin").ok()?;
    let stream = env
        .call_method(
            &cl,
            "getResourceAsStream",
            "(Ljava/lang/String;)Ljava/io/InputStream;",
            &[JValue::Object(&res_name.into())],
        )
        .ok()?
        .l()
        .ok()?;
    if stream.is_null() {
        return None;
    }
    let bytes_obj = env
        .call_method(&stream, "readAllBytes", "()[B", &[])
        .ok()?
        .l()
        .ok()?;
    let _ = env.call_method(&stream, "close", "()V", &[]);
    let byte_arr = JByteArray::from(bytes_obj);
    let raw: Vec<u8> = env.convert_byte_array(&byte_arr).ok()?;
    CompactMappings::decode(&raw).ok()
}

pub fn get_mappings(env_opt: Option<&mut JNIEnv>) -> &'static CompactMappings {
    MAPPINGS.get_or_init(|| {
        if let Some(env) = env_opt {
            if let Some(m) = try_load_from_classloader(env) {
                return m;
            }
        }
        if let Ok(path) = std::env::var("FABRIC_RS_MAPPINGS") {
            if let Ok(txt) = std::fs::read_to_string(path) {
                if let Ok(tiny) = TinyMappings::parse(&txt) {
                    return CompactMappings::from_tiny(&tiny);
                }
            }
        }
        CompactMappings::default()
    })
}

/// Detects whether the current JVM runs obfuscated Intermediary Minecraft (`<= 1.21.11`)
/// vs unobfuscated Minecraft (`26.x+`).
pub fn is_intermediary(env: &mut JNIEnv) -> bool {
    *IS_INTERMEDIARY.get_or_init(|| {
        let is_named = match env.find_class("net/minecraft/world/item/Item") {
            Ok(_) => true,
            Err(_) => {
                let _ = env.exception_clear();
                false
            }
        };
        !is_named
    })
}

fn mapping_resolver_map_class(env: &mut JNIEnv, dot_name: &str) -> Option<String> {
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
    let resolver = env
        .call_method(
            &loader,
            "getMappingResolver",
            "()Lnet/fabricmc/loader/api/MappingResolver;",
            &[],
        )
        .ok()?
        .l()
        .ok()?;
    let ns = env.new_string("named").ok()?;
    let cls_arg = env.new_string(dot_name).ok()?;
    let res = env
        .call_method(
            &resolver,
            "mapClassName",
            "(Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;",
            &[JValue::Object(&ns.into()), JValue::Object(&cls_arg.into())],
        )
        .ok()?
        .l()
        .ok()?;
    let jstr = JString::from(res);
    let mapped: String = env.get_string(&jstr).ok()?.into();
    Some(mapped.replace('.', "/"))
}

pub fn remap_class<'a>(env: &mut JNIEnv, internal_name: &'a str) -> Cow<'a, str> {
    if !is_intermediary(env) {
        return Cow::Borrowed(internal_name);
    }

    let norm = internal_name.replace('.', "/");
    let cache_key = format!("c:{norm}");
    if let Ok(guard) = dynamic_cache().read() {
        if let Some(hit) = guard.get(&cache_key) {
            return Cow::Owned(hit.clone());
        }
    }

    let mappings = get_mappings(Some(env));
    if let Some(hit) = mappings.class_map.get(&norm) {
        return Cow::Borrowed(hit.as_str());
    }

    if let Some(resolved) = mapping_resolver_map_class(env, &norm.replace('/', ".")) {
        if resolved != norm {
            if let Ok(mut guard) = dynamic_cache().write() {
                guard.insert(cache_key, resolved.clone());
            }
            return Cow::Owned(resolved);
        }
    }

    Cow::Owned(norm)
}

pub fn remap_method<'a>(
    env: &mut JNIEnv,
    owner: &str,
    method_name: &'a str,
    desc: &str,
) -> Cow<'a, str> {
    if !is_intermediary(env) || method_name == "<init>" || method_name == "<clinit>" {
        return Cow::Borrowed(method_name);
    }

    let owner_norm = owner.replace('.', "/");
    let cache_key = format!("m:{owner_norm}:{method_name}:{desc}");
    if let Ok(guard) = dynamic_cache().read() {
        if let Some(hit) = guard.get(&cache_key) {
            return Cow::Owned(hit.clone());
        }
    }

    let mappings = get_mappings(Some(env));
    let inter_desc = core_remap_desc(desc, &mappings.class_map);

    for candidate_desc in [desc, inter_desc.as_str()] {
        if let Some(hit) = mappings
            .method_map
            .get(&(owner_norm.clone(), method_name.to_string(), candidate_desc.to_string()))
        {
            return Cow::Borrowed(hit.as_str());
        }
        if let Some(inter_owner) = mappings.class_map.get(&owner_norm) {
            if let Some(hit) = mappings.method_map.get(&(
                inter_owner.clone(),
                method_name.to_string(),
                candidate_desc.to_string(),
            )) {
                return Cow::Borrowed(hit.as_str());
            }
        }
    }

    // Walk class hierarchy at runtime using JVM reflection + MappingResolver
    if let Some(resolved) = resolve_method_hierarchy_via_loader(env, &owner_norm, method_name, desc) {
        if let Ok(mut guard) = dynamic_cache().write() {
            guard.insert(cache_key, resolved.clone());
        }
        return Cow::Owned(resolved);
    }

    Cow::Borrowed(method_name)
}

pub fn remap_field<'a>(
    env: &mut JNIEnv,
    owner: &str,
    field_name: &'a str,
    desc: &str,
) -> Cow<'a, str> {
    if !is_intermediary(env) {
        return Cow::Borrowed(field_name);
    }

    let owner_norm = owner.replace('.', "/");
    let cache_key = format!("f:{owner_norm}:{field_name}:{desc}");
    if let Ok(guard) = dynamic_cache().read() {
        if let Some(hit) = guard.get(&cache_key) {
            return Cow::Owned(hit.clone());
        }
    }

    let mappings = get_mappings(Some(env));
    if let Some(hit) = mappings
        .field_map
        .get(&(owner_norm.clone(), field_name.to_string()))
    {
        return Cow::Borrowed(hit.as_str());
    }
    if let Some(inter_owner) = mappings.class_map.get(&owner_norm) {
        if let Some(hit) = mappings
            .field_map
            .get(&(inter_owner.clone(), field_name.to_string()))
        {
            return Cow::Borrowed(hit.as_str());
        }
    }

    if let Some(resolved) = resolve_field_via_loader(env, &owner_norm, field_name, desc) {
        if let Ok(mut guard) = dynamic_cache().write() {
            guard.insert(cache_key, resolved.clone());
        }
        return Cow::Owned(resolved);
    }

    Cow::Borrowed(field_name)
}

pub fn remap_descriptor(env: &mut JNIEnv, desc: &str) -> String {
    if !is_intermediary(env) {
        return desc.to_string();
    }
    let mappings = get_mappings(Some(env));
    core_remap_desc(desc, &mappings.class_map)
}

/// Collects `start_internal` plus all transitive superclasses and interfaces in BFS order (dot-free internal names).
fn collect_supertypes_bfs(env: &mut JNIEnv, start_internal: &str, max_types: usize) -> Vec<String> {
    let mut visited = std::collections::HashSet::new();
    let mut queue = std::collections::VecDeque::new();
    let mut out = Vec::new();

    if let Ok(start_cls) = env.find_class(start_internal) {
        let start_obj = JObject::from(start_cls);
        if visited.insert(start_internal.to_string()) {
            queue.push_back((start_internal.to_string(), start_obj));
        }
    } else {
        let _ = env.exception_clear();
        return out;
    }

    while let Some((cls_name, cls_obj)) = queue.pop_front() {
        out.push(cls_name);
        if out.len() >= max_types {
            break;
        }

        if let Ok(sup_val) = env.call_method(&cls_obj, "getSuperclass", "()Ljava/lang/Class;", &[]) {
            if let Ok(sup) = sup_val.l() {
                if !sup.is_null() {
                    if let Ok(name_val) =
                        env.call_method(&sup, "getName", "()Ljava/lang/String;", &[])
                    {
                        if let Ok(name_obj) = name_val.l() {
                            if let Ok(jstr) = env.get_string(&JString::from(name_obj)) {
                                let sup_internal = String::from(jstr).replace('.', "/");
                                if visited.insert(sup_internal.clone()) {
                                    queue.push_back((sup_internal, sup));
                                }
                            }
                        }
                    }
                }
            }
        } else {
            let _ = env.exception_clear();
        }

        if let Ok(ifaces_val) =
            env.call_method(&cls_obj, "getInterfaces", "()[Ljava/lang/Class;", &[])
        {
            if let Ok(ifaces_obj) = ifaces_val.l() {
                if !ifaces_obj.is_null() {
                    let arr = jni::objects::JObjectArray::from(ifaces_obj);
                    if let Ok(len) = env.get_array_length(&arr) {
                        for idx in 0..len {
                            let Ok(iface) = env.get_object_array_element(&arr, idx) else {
                                continue;
                            };
                            if iface.is_null() {
                                continue;
                            }
                            if let Ok(name_val) =
                                env.call_method(&iface, "getName", "()Ljava/lang/String;", &[])
                            {
                                if let Ok(name_obj) = name_val.l() {
                                    if let Ok(jstr) = env.get_string(&JString::from(name_obj)) {
                                        let iface_internal = String::from(jstr).replace('.', "/");
                                        if visited.insert(iface_internal.clone()) {
                                            queue.push_back((iface_internal, iface));
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        } else {
            let _ = env.exception_clear();
        }
    }

    out
}

fn mapping_resolver_instance<'a>(env: &mut JNIEnv<'a>) -> Option<JObject<'a>> {
    let fl_cls = env.find_class("net/fabricmc/loader/api/FabricLoader").ok()?;
    let loader = env
        .call_static_method(fl_cls, "getInstance", "()Lnet/fabricmc/loader/api/FabricLoader;", &[])
        .ok()?
        .l()
        .ok()?;
    env.call_method(
        &loader,
        "getMappingResolver",
        "()Lnet/fabricmc/loader/api/MappingResolver;",
        &[],
    )
    .ok()?
    .l()
    .ok()
}

fn resolve_method_hierarchy_via_loader(
    env: &mut JNIEnv,
    owner_norm: &str,
    method_name: &str,
    desc: &str,
) -> Option<String> {
    let mappings = get_mappings(Some(env));
    let inter_owner = remap_class(env, owner_norm).into_owned();
    let inter_desc = core_remap_desc(desc, &mappings.class_map);

    let resolver = mapping_resolver_instance(env);
    let ns_j = resolver.as_ref().and_then(|_| env.new_string("named").ok());
    let method_j = resolver.as_ref().and_then(|_| env.new_string(method_name).ok());
    let desc_j = resolver.as_ref().and_then(|_| env.new_string(&inter_desc).ok());

    for type_internal in collect_supertypes_bfs(env, &inter_owner, 64) {
        if let Some(hit) = mappings
            .method_map
            .get(&(type_internal.clone(), method_name.to_string(), inter_desc.clone()))
            .or_else(|| {
                mappings
                    .method_map
                    .get(&(type_internal.clone(), method_name.to_string(), desc.to_string()))
            })
        {
            return Some(hit.clone());
        }

        if let (Some(res), Some(ns), Some(meth), Some(dsc)) =
            (resolver.as_ref(), ns_j.as_ref(), method_j.as_ref(), desc_j.as_ref())
        {
            if let Ok(owner_j) = env.new_string(type_internal.replace('/', ".")) {
                if let Ok(val) = env.call_method(
                    res,
                    "mapMethodName",
                    "(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;",
                    &[
                        JValue::Object(ns.as_ref()),
                        JValue::Object(&owner_j.into()),
                        JValue::Object(meth.as_ref()),
                        JValue::Object(dsc.as_ref()),
                    ],
                ) {
                    if let Ok(obj) = val.l() {
                        if let Ok(jstr) = env.get_string(&JString::from(obj)) {
                            let s: String = jstr.into();
                            if s != method_name {
                                return Some(s);
                            }
                        }
                    }
                } else {
                    let _ = env.exception_clear();
                }
            }
        }
    }
    None
}

fn resolve_field_via_loader(
    env: &mut JNIEnv,
    owner_norm: &str,
    field_name: &str,
    desc: &str,
) -> Option<String> {
    let mappings = get_mappings(Some(env));
    let inter_owner = remap_class(env, owner_norm).into_owned();
    let inter_desc = core_remap_desc(desc, &mappings.class_map);

    let resolver = mapping_resolver_instance(env);
    let ns_j = resolver.as_ref().and_then(|_| env.new_string("named").ok());
    let field_j = resolver.as_ref().and_then(|_| env.new_string(field_name).ok());
    let desc_j = resolver.as_ref().and_then(|_| env.new_string(&inter_desc).ok());

    for type_internal in collect_supertypes_bfs(env, &inter_owner, 64) {
        if let Some(hit) = mappings
            .field_map
            .get(&(type_internal.clone(), field_name.to_string()))
        {
            return Some(hit.clone());
        }

        if let (Some(res), Some(ns), Some(fld), Some(dsc)) =
            (resolver.as_ref(), ns_j.as_ref(), field_j.as_ref(), desc_j.as_ref())
        {
            if let Ok(owner_j) = env.new_string(type_internal.replace('/', ".")) {
                if let Ok(val) = env.call_method(
                    res,
                    "mapFieldName",
                    "(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;",
                    &[
                        JValue::Object(ns.as_ref()),
                        JValue::Object(&owner_j.into()),
                        JValue::Object(fld.as_ref()),
                        JValue::Object(dsc.as_ref()),
                    ],
                ) {
                    if let Ok(obj) = val.l() {
                        if let Ok(jstr) = env.get_string(&JString::from(obj)) {
                            let s: String = jstr.into();
                            if s != field_name {
                                return Some(s);
                            }
                        }
                    }
                } else {
                    let _ = env.exception_clear();
                }
            }
        }
    }
    None
}
