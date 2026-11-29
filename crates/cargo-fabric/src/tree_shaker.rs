use std::collections::{HashMap, HashSet};

use fabric_rs_core::compact_mappings::CompactMappings;
use fabric_rs_core::metadata::{extract_metadata_from_bytes, ExtractedBinaryMetadata};
use fabric_rs_core::tiny::TinyMappings;
use object::{Object, ObjectSection};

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

    let payload = CompactMappings {
        class_map,
        method_map,
        field_map,
    };
    let out = payload.encode_bin()?;
    Ok((retained, out))
}

#[cfg(test)]
mod tests {
    use super::*;
    use fabric_rs_core::tiny::{ClassMapping, FieldMapping, MethodMapping};

    #[test]
    fn tree_shakes_and_encodes_1_20_mappings_without_json_key_error() {
        let tiny = TinyMappings {
            namespaces: vec!["intermediary".to_string(), "named".to_string()],
            classes: vec![
                ClassMapping {
                    names: vec![
                        "net/minecraft/class_1792".to_string(),
                        "net/minecraft/world/item/Item".to_string(),
                    ],
                    methods: vec![MethodMapping {
                        desc: "()Ljava/lang/String;".to_string(),
                        names: vec!["method_7876".to_string(), "getDescriptionId".to_string()],
                    }],
                    fields: vec![FieldMapping {
                        desc: "I".to_string(),
                        names: vec!["field_8013".to_string(), "maxStackSize".to_string()],
                    }],
                },
                ClassMapping {
                    names: vec![
                        "net/minecraft/class_9999".to_string(),
                        "net/minecraft/unused/Unused".to_string(),
                    ],
                    methods: Vec::new(),
                    fields: Vec::new(),
                },
            ],
            class_map: HashMap::new(),
            rev_class_map: HashMap::new(),
        };

        let meta = ExtractedBinaryMetadata::default();
        let (retained, bin) =
            build_tree_shaken_mappings_bin(&tiny, b"", &meta).expect("1.20 packaging must succeed");
        assert_eq!(retained, 1);

        let decoded = CompactMappings::decode(&bin).expect("runtime decode must succeed");
        assert_eq!(
            decoded
                .class_map
                .get("net/minecraft/world/item/Item")
                .map(String::as_str),
            Some("net/minecraft/class_1792")
        );
        assert_eq!(
            decoded
                .method_map
                .get(&(
                    "net/minecraft/world/item/Item".to_string(),
                    "getDescriptionId".to_string(),
                    "()Ljava/lang/String;".to_string(),
                ))
                .map(String::as_str),
            Some("method_7876")
        );
        assert_eq!(
            decoded
                .field_map
                .get(&(
                    "net/minecraft/world/item/Item".to_string(),
                    "maxStackSize".to_string(),
                ))
                .map(String::as_str),
            Some("field_8013")
        );
    }
}
