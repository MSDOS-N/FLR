//! Runtime detection and remapping between unobfuscated (`26.x+`) and Intermediary (`<= 1.21.11`)
//! Minecraft namespaces via tree-shaken `fabric_rs_mappings.bin` (`FLRMAP02`).

use std::borrow::Cow;
use std::collections::HashMap;
use std::io::Read;
use std::sync::{OnceLock, RwLock};

use fabric_rs_core::descriptor::remap_descriptor as core_remap_desc;
use fabric_rs_core::tiny::TinyMappings;
use flate2::read::ZlibDecoder;
use jni::objects::{JByteArray, JObject, JString, JValue};
use jni::JNIEnv;

pub const MAPPINGS_BIN_MAGIC: &[u8; 8] = b"FLRMAP02";

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct CompactMappings {
    pub class_map: HashMap<String, String>,
    pub method_map: HashMap<(String, String, String), String>,
    pub field_map: HashMap<(String, String), String>,
}

impl CompactMappings {
    pub fn from_tiny(tiny: &TinyMappings) -> Self {
        let mut class_map = HashMap::new();
        let mut method_map = HashMap::new();
        let mut field_map = HashMap::new();

        for cls in &tiny.classes {
            if cls.names.len() < 2 {
                continue;
            }
            let inter = &cls.names[0];
            let named = &cls.names[1];
            class_map.insert(named.clone(), inter.clone());
            for m in &cls.methods {
                if m.names.len() >= 2 {
                    method_map.insert(
                        (named.clone(), m.names[1].clone(), m.desc.clone()),
                        m.names[0].clone(),
                    );
                    method_map.insert(
                        (inter.clone(), m.names[1].clone(), m.desc.clone()),
                        m.names[0].clone(),
                    );
                }
            }
            for f in &cls.fields {
                if f.names.len() >= 2 {
                    field_map.insert((named.clone(), f.names[1].clone()), f.names[0].clone());
                    field_map.insert((inter.clone(), f.names[1].clone()), f.names[0].clone());
                }
            }
        }

        Self {
            class_map,
            method_map,
            field_map,
        }
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() < MAPPINGS_BIN_MAGIC.len() || &bytes[..8] != MAPPINGS_BIN_MAGIC {
            return Err("Invalid fabric_rs_mappings.bin magic header".to_string());
        }
        let mut decoder = ZlibDecoder::new(&bytes[8..]);
        let mut json = Vec::new();
        decoder
            .read_to_end(&mut json)
            .map_err(|e| format!("Failed to decompress mappings: {e}"))?;
        serde_json::from_slice(&json).map_err(|e| format!("Failed to deserialize mappings: {e}"))
    }
}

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

fn resolve_method_hierarchy_via_loader(
    env: &mut JNIEnv,
    owner_norm: &str,
    method_name: &str,
    desc: &str,
) -> Option<String> {
    let mappings = get_mappings(Some(env));
    let inter_owner = remap_class(env, owner_norm).into_owned();
    let inter_desc = core_remap_desc(desc, &mappings.class_map);

    let fl_cls = env.find_class("net/fabricmc/loader/api/FabricLoader").ok()?;
    let loader = env
        .call_static_method(fl_cls, "getInstance", "()Lnet/fabricmc/loader/api/FabricLoader;", &[])
        .ok()?
        .l()
        .ok()?;
    let resolver = env
        .call_method(&loader, "getMappingResolver", "()Lnet/fabricmc/loader/api/MappingResolver;", &[])
        .ok()?
        .l()
        .ok()?;

    let ns_j = env.new_string("named").ok()?;
    let owner_j = env.new_string(inter_owner.replace('/', ".")).ok()?;
    let method_j = env.new_string(method_name).ok()?;
    let desc_j = env.new_string(&inter_desc).ok()?;

    if let Ok(val) = env.call_method(
        &resolver,
        "mapMethodName",
        "(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;",
        &[
            JValue::Object(&ns_j.into()),
            JValue::Object(&owner_j.into()),
            JValue::Object(&method_j.into()),
            JValue::Object(&desc_j.into()),
        ],
    ) {
        if let Ok(obj) = val.l() {
            let s: String = env.get_string(&JString::from(obj)).ok()?.into();
            if s != method_name {
                return Some(s);
            }
        }
    } else {
        let _ = env.exception_clear();
    }

    // Walk superclasses via Class.getSuperclass()
    let mut curr_obj = JObject::from(env.find_class(&inter_owner).ok()?);
    for _ in 0..12 {
        let sup = env
            .call_method(&curr_obj, "getSuperclass", "()Ljava/lang/Class;", &[])
            .ok()?
            .l()
            .ok()?;
        if sup.is_null() {
            break;
        }
        let sup_name_obj = env
            .call_method(&sup, "getName", "()Ljava/lang/String;", &[])
            .ok()?
            .l()
            .ok()?;
        let sup_dot: String = env.get_string(&JString::from(sup_name_obj)).ok()?.into();
        let sup_internal = sup_dot.replace('.', "/");
        if let Some(hit) = mappings
            .method_map
            .get(&(sup_internal.clone(), method_name.to_string(), inter_desc.clone()))
            .or_else(|| {
                mappings
                    .method_map
                    .get(&(sup_internal, method_name.to_string(), desc.to_string()))
            })
        {
            return Some(hit.clone());
        }
        curr_obj = sup;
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

    let fl_cls = env.find_class("net/fabricmc/loader/api/FabricLoader").ok()?;
    let loader = env
        .call_static_method(fl_cls, "getInstance", "()Lnet/fabricmc/loader/api/FabricLoader;", &[])
        .ok()?
        .l()
        .ok()?;
    let resolver = env
        .call_method(&loader, "getMappingResolver", "()Lnet/fabricmc/loader/api/MappingResolver;", &[])
        .ok()?
        .l()
        .ok()?;

    let ns_j = env.new_string("named").ok()?;
    let owner_j = env.new_string(inter_owner.replace('/', ".")).ok()?;
    let field_j = env.new_string(field_name).ok()?;
    let desc_j = env.new_string(&inter_desc).ok()?;

    if let Ok(val) = env.call_method(
        &resolver,
        "mapFieldName",
        "(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;",
        &[
            JValue::Object(&ns_j.into()),
            JValue::Object(&owner_j.into()),
            JValue::Object(&field_j.into()),
            JValue::Object(&desc_j.into()),
        ],
    ) {
        if let Ok(obj) = val.l() {
            let s: String = env.get_string(&JString::from(obj)).ok()?.into();
            if s != field_name {
                return Some(s);
            }
        }
    } else {
        let _ = env.exception_clear();
    }
    None
}
