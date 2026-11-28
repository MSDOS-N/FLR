use std::collections::{HashMap, HashSet};
use std::io::Write;

use fabric_rs_core::metadata::{extract_metadata_from_bytes, ExtractedBinaryMetadata};
use fabric_rs_core::tiny::TinyMappings;
use flate2::write::ZlibEncoder;
use flate2::Compression;
use object::{Object, ObjectSection};
use serde::Serialize;

pub const MAPPINGS_BIN_MAGIC: &[u8; 8] = b"FLRMAP02";

#[derive(Debug, Clone, Serialize)]
struct CompactMappingsPayload {
    class_map: HashMap<String, String>,
    method_map: HashMap<(String, String, String), String>,
    field_map: HashMap<(String, String), String>,
}

/// Extracts `FLRMET02` records from ELF/PE/Mach-O metadata sections (`.flr_meta` / `.flrmeta` / `__flr_meta`),
/// falling back to a full binary scan if sections were merged.
pub fn extract_metadata_from_binary(binary_bytes: &[u8]) -> ExtractedBinaryMetadata {
    if let Ok(obj) = object::File::parse(binary_bytes) {
        let mut combined = Vec::new();
        for section in obj.sections() {
            if let Ok(name) = section.name() {
                if name == ".flr_meta" || name == ".flrmeta" || name == "__flr_meta" {
                    if let Ok(data) = section.data() {
                        combined.extend_from_slice(data);
                    }
                }
            }
        }
        if !combined.is_empty() {
            let meta = extract_metadata_from_bytes(&combined);
            if !meta.entrypoints.is_empty()
                || !meta.mixins.is_empty()
                || !meta.subclasses.is_empty()
                || meta.uses_dynamic_bridge
            {
                return meta;
            }
        }
    }
    extract_metadata_from_bytes(binary_bytes)
}

/// Extracts ASCII strings from compiled binary bytes to prune unused Intermediary mappings.
fn extract_binary_tokens(bytes: &[u8]) -> HashSet<String> {
    let mut tokens = HashSet::new();
    let prefixes: &[&[u8]] = &[
        b"net/minecraft/",
        b"com/mojang/",
        b"net/fabricmc/",
        b"class_",
        b"method_",
        b"field_",
    ];
    for &prefix in prefixes {
        let mut pos = 0;
        while let Some(rel) = bytes[pos..].windows(prefix.len()).position(|w| w == prefix) {
            let abs = pos + rel;
            let mut end = abs + prefix.len();
            while end < bytes.len() {
                let b = bytes[end];
                if b.is_ascii_alphanumeric() || b == b'_' || b == b'/' || b == b'$' {
                    end += 1;
                } else {
                    break;
                }
            }
            if let Ok(s) = std::str::from_utf8(&bytes[abs..end]) {
                tokens.insert(s.to_string());
            }
            pos = abs + prefix.len();
        }
    }
    tokens
}

const CORE_RUNTIME_CLASSES: &[&str] = &[
    "net/minecraft/world/item/Item",
    "net/minecraft/world/item/Item$Properties",
    "net/minecraft/world/item/BlockItem",
    "net/minecraft/world/item/ItemStack",
    "net/minecraft/world/item/Rarity",
    "net/minecraft/world/level/block/Block",
    "net/minecraft/world/level/block/state/BlockBehaviour$Properties",
    "net/minecraft/world/level/block/state/BlockBehaviour$BlockStateBase",
    "net/minecraft/world/level/block/state/BlockState",
    "net/minecraft/world/level/Level",
    "net/minecraft/server/level/ServerLevel",
    "net/minecraft/server/MinecraftServer",
    "net/minecraft/core/BlockPos",
    "net/minecraft/core/Vec3i",
    "net/minecraft/core/Registry",
    "net/minecraft/core/registries/BuiltInRegistries",
    "net/minecraft/core/registries/Registries",
    "net/minecraft/resources/ResourceLocation",
    "net/minecraft/resources/ResourceKey",
    "net/minecraft/network/chat/Component",
    "net/minecraft/commands/Commands",
    "net/minecraft/commands/CommandSourceStack",
    "net/minecraft/server/level/ServerPlayer",
    "net/minecraft/world/entity/player/Player",
    "net/minecraft/world/entity/Entity",
    "net/minecraft/world/entity/LivingEntity",
    "net/minecraft/world/InteractionResult",
    "net/minecraft/nbt/CompoundTag",
];

/// Tree-shakes `TinyMappings` strictly to classes referenced by the binary, mixins, subclasses,
/// and core `fabric-rs` runtime, returning `FLRMAP02` zlib-compressed bytes.
pub fn build_tree_shaken_mappings_bin(
    full: &TinyMappings,
    binary_bytes: &[u8],
    meta: &ExtractedBinaryMetadata,
) -> Result<(usize, Vec<u8>), String> {
    let tokens = extract_binary_tokens(binary_bytes);
    let mut extra_roots: HashSet<String> = HashSet::new();
    for cls in CORE_RUNTIME_CLASSES {
        extra_roots.insert((*cls).to_string());
    }
    for cls in &meta.referenced_classes {
        extra_roots.insert(cls.replace('.', "/"));
    }
    for mx in &meta.mixins {
        extra_roots.insert(mx.target_class.replace('.', "/"));
    }
    for sub in &meta.subclasses {
        extra_roots.insert(sub.super_class.replace('.', "/"));
        for iface in &sub.interfaces {
            extra_roots.insert(iface.replace('.', "/"));
        }
    }

    let mut class_map = HashMap::new();
    let mut method_map = HashMap::new();
    let mut field_map = HashMap::new();
    let mut retained = 0usize;

    for c in &full.classes {
        if c.names.len() < 2 {
            continue;
        }
        let inter = &c.names[0];
        let named = &c.names[1];

        let keep = extra_roots.contains(named)
            || extra_roots.contains(inter)
            || tokens.contains(named)
            || tokens.contains(inter)
            || tokens.iter().any(|t| t.starts_with(named));

        if !keep {
            continue;
        }
        retained += 1;
        class_map.insert(named.clone(), inter.clone());
        for m in &c.methods {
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
        for f in &c.fields {
            if f.names.len() >= 2 {
                field_map.insert((named.clone(), f.names[1].clone()), f.names[0].clone());
                field_map.insert((inter.clone(), f.names[1].clone()), f.names[0].clone());
            }
        }
    }

    let payload = CompactMappingsPayload {
        class_map,
        method_map,
        field_map,
    };
    let json = serde_json::to_vec(&payload).map_err(|e| e.to_string())?;
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(&json).map_err(|e| e.to_string())?;
    let compressed = encoder.finish().map_err(|e| e.to_string())?;

    let mut out = Vec::with_capacity(MAPPINGS_BIN_MAGIC.len() + compressed.len());
    out.extend_from_slice(MAPPINGS_BIN_MAGIC);
    out.extend_from_slice(&compressed);
    Ok((retained, out))
}
