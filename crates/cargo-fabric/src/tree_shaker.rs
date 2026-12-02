use std::collections::{HashMap, HashSet, VecDeque};

use fabric_rs_core::compact_mappings::CompactMappings;
use fabric_rs_core::index::SdkIndex;
use fabric_rs_core::metadata::{
    extract_metadata_from_bytes, ExtractedBinaryMetadata, FLR_PROTOCOL_VERSION,
};
use fabric_rs_core::tiny::TinyMappings;
use object::{Object, ObjectSection};

/// Validates binary `SdkMeta` protocol and SDK version against `cargo-fabric`.
/// Returns an `Err` on incompatible protocol major mismatch, or `Ok(Some(warning))` on semver drift.
pub fn validate_sdk_metadata(
    meta: &ExtractedBinaryMetadata,
    expected_cli_version: &str,
) -> Result<Option<String>, String> {
    if let Some(proto) = meta.protocol_version
        && proto != FLR_PROTOCOL_VERSION {
            return Err(format!(
                "Incompatible FLR binary metadata protocol v{proto} (cargo-fabric {expected_cli_version} expects protocol v{FLR_PROTOCOL_VERSION}). Update `fabric-rs-sdk` and `cargo-fabric` to matching versions."
            ));
        }
    if let Some(ref sdk_ver) = meta.sdk_version
        && sdk_ver != expected_cli_version {
            return Ok(Some(format!(
                "Mod was compiled against `fabric-rs-sdk {sdk_ver}`, whereas `cargo-fabric` is `{expected_cli_version}`."
            )));
        }
    Ok(None)
}

/// Extracts `FLRMET02` records from ELF/PE/Mach-O metadata sections (`.flr_meta` / `.flrmeta` / `__flr_meta`),
/// falling back to a full binary scan if sections were merged.
pub fn extract_metadata_from_binary(binary_bytes: &[u8]) -> ExtractedBinaryMetadata {
    if let Ok(obj) = object::File::parse(binary_bytes) {
        let mut combined = Vec::new();
        for section in obj.sections() {
            if let Ok(name) = section.name()
                && (name == ".flr_meta" || name == ".flrmeta" || name == "__flr_meta")
                    && let Ok(data) = section.data() {
                        combined.extend_from_slice(data);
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
    let prefixes: &[(&[u8], bool)] = &[
        (b"net/minecraft/", false),
        (b"com/mojang/", false),
        (b"net/fabricmc/", false),
        (b"net.minecraft.", true),
        (b"com.mojang.", true),
        (b"net.fabricmc.", true),
        (b"class_", false),
        (b"method_", false),
        (b"field_", false),
    ];
    for &(prefix, dotted) in prefixes {
        let mut pos = 0;
        while let Some(rel) = bytes[pos..].windows(prefix.len()).position(|w| w == prefix) {
            let abs = pos + rel;
            let mut end = abs + prefix.len();
            while end < bytes.len() {
                let b = bytes[end];
                if b.is_ascii_alphanumeric()
                    || b == b'_'
                    || b == b'/'
                    || b == b'$'
                    || (dotted && b == b'.')
                {
                    end += 1;
                } else {
                    break;
                }
            }
            if let Ok(s) = std::str::from_utf8(&bytes[abs..end]) {
                let normalized = if dotted {
                    s.replace('.', "/")
                } else {
                    s.to_string()
                };
                tokens.insert(normalized);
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
    "net/minecraft/world/item/Items",
    "net/minecraft/world/item/Rarity",
    "net/minecraft/world/item/CreativeModeTab",
    "net/minecraft/world/item/CreativeModeTab$Output",
    "net/minecraft/world/item/CreativeModeTab$Builder",
    "net/minecraft/world/level/block/Block",
    "net/minecraft/world/level/block/SoundType",
    "net/minecraft/world/level/block/state/BlockBehaviour",
    "net/minecraft/world/level/block/state/BlockBehaviour$Properties",
    "net/minecraft/world/level/block/state/BlockBehaviour$BlockStateBase",
    "net/minecraft/world/level/block/state/BlockState",
    "net/minecraft/world/level/block/state/properties/BlockStateProperties",
    "net/minecraft/world/level/material/MapColor",
    "net/minecraft/world/level/block/entity/BlockEntity",
    "net/minecraft/world/level/LevelHeightAccessor",
    "net/minecraft/world/level/BlockGetter",
    "net/minecraft/world/level/LevelReader",
    "net/minecraft/world/level/LevelWriter",
    "net/minecraft/world/level/LevelAccessor",
    "net/minecraft/world/level/Level",
    "net/minecraft/sounds/SoundEvent",
    "net/minecraft/sounds/SoundEvents",
    "net/minecraft/server/level/ServerLevel",
    "net/minecraft/server/level/ServerChunkCache",
    "net/minecraft/server/level/ChunkMap",
    "net/minecraft/server/level/ChunkHolder$PlayerProvider",
    "net/minecraft/world/level/chunk/ChunkSource",
    "net/minecraft/world/level/chunk/ChunkAccess",
    "net/minecraft/world/level/chunk/LevelChunk",
    "net/minecraft/world/level/chunk/LevelChunkSection",
    "net/minecraft/world/ticks/LevelTicks",
    "net/minecraft/server/MinecraftServer",
    "net/minecraft/server/players/PlayerList",
    "net/minecraft/server/network/ServerPlayerConnection",
    "net/minecraft/server/network/ServerGamePacketListenerImpl",
    "net/minecraft/core/BlockPos",
    "net/minecraft/core/Vec3i",
    "net/minecraft/core/Registry",
    "net/minecraft/core/RegistryAccess",
    "net/minecraft/core/HolderLookup$Provider",
    "net/minecraft/core/HolderLookup$RegistryLookup",
    "net/minecraft/core/HolderGetter",
    "net/minecraft/core/registries/BuiltInRegistries",
    "net/minecraft/core/registries/Registries",
    "net/minecraft/resources/ResourceLocation",
    "net/minecraft/resources/ResourceKey",
    "net/minecraft/network/chat/Component",
    "net/minecraft/commands/Commands",
    "net/minecraft/commands/CommandSourceStack",
    "net/minecraft/commands/SharedSuggestionProvider",
    "net/minecraft/server/level/ServerPlayer",
    "net/minecraft/world/entity/player/Player",
    "net/minecraft/world/entity/Entity",
    "net/minecraft/world/entity/EntityType",
    "net/minecraft/world/entity/LivingEntity",
    "net/minecraft/world/InteractionHand",
    "net/minecraft/world/InteractionResult",
    "net/minecraft/world/InteractionResult$Success",
    "net/minecraft/world/InteractionResult$Fail",
    "net/minecraft/world/InteractionResult$Pass",
    "net/minecraft/world/Container",
    "net/minecraft/world/WorldlyContainer",
    "net/minecraft/core/Direction",
    "net/minecraft/core/Direction$Axis",
    "net/minecraft/core/Holder",
    "net/minecraft/world/phys/Vec3",
    "net/minecraft/network/chat/Style",
    "net/minecraft/network/chat/ClickEvent",
    "net/minecraft/network/chat/ClickEvent$Action",
    "net/minecraft/world/level/chunk/LevelChunk$BoundTickingBlockEntity",
    "net/minecraft/world/level/redstone/CollectingNeighborUpdater",
    "net/minecraft/world/level/block/piston/PistonBaseBlock",
    "net/minecraft/world/level/NaturalSpawner",
    "net/minecraft/Util",
    "net/minecraft/nbt/CompoundTag",
    "net/minecraft/nbt/ListTag",
    "net/minecraft/nbt/NbtIo",
    "net/minecraft/nbt/NbtAccounter",
    "net/minecraft/nbt/NbtUtils",
];

fn expand_hierarchy_closure(seeds: &HashSet<String>, sdk_index: &SdkIndex) -> HashSet<String> {
    let mut closed = HashSet::new();
    let mut queue = VecDeque::new();
    for s in seeds {
        if closed.insert(s.clone()) {
            queue.push_back(s.clone());
        }
    }
    while let Some(cur) = queue.pop_front() {
        if let Some(cls) = sdk_index.find_class(&cur) {
            for name in [cls.name.as_str(), cls.runtime_name.as_str()] {
                if closed.insert(name.to_string()) {
                    queue.push_back(name.to_string());
                }
            }
            if let Some(ref sup) = cls.super_name
                && closed.insert(sup.clone()) {
                    queue.push_back(sup.clone());
                }
            for iface in &cls.interfaces {
                if closed.insert(iface.clone()) {
                    queue.push_back(iface.clone());
                }
            }
        }
    }
    closed
}

/// Tree-shakes `TinyMappings` strictly to classes referenced by the binary, mixins, subclasses,
/// their transitive superclasses/interfaces, and core `fabric-rs` runtime, returning `FLRMAP02` zlib-compressed bytes.
pub fn build_tree_shaken_mappings_bin(
    full: &TinyMappings,
    binary_bytes: &[u8],
    meta: &ExtractedBinaryMetadata,
    sdk_index: Option<&SdkIndex>,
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

    let mut matched_seeds = extra_roots.clone();
    for t in &tokens {
        matched_seeds.insert(t.clone());
    }
    for c in &full.classes {
        if c.names.len() < 2 {
            continue;
        }
        let inter = &c.names[0];
        let named = &c.names[1];
        // Note: LLVM .rodata often packs adjacent `&str` literals without NUL bytes
        // (e.g. "net/minecraft/UtilbackgroundExecutor"), so prefix matching on `named` is required.
        if tokens.iter().any(|t| t == named || t == inter || t.starts_with(named)) {
            matched_seeds.insert(named.clone());
            matched_seeds.insert(inter.clone());
        }
        if let Some((outer, inner)) = named.split_once('$')
            && !inner.chars().all(|ch| ch.is_ascii_digit())
                && (matched_seeds.contains(outer) || extra_roots.contains(outer))
            {
                matched_seeds.insert(named.clone());
                matched_seeds.insert(inter.clone());
            }
    }

    let keep_set = if let Some(idx) = sdk_index {
        expand_hierarchy_closure(&matched_seeds, idx)
    } else {
        matched_seeds
    };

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

        // Keep every class name mapping so `remap_class` and descriptor remapping never miss referenced types.
        class_map.insert(named.clone(), inter.clone());

        let keep = keep_set.contains(named) || keep_set.contains(inter);
        if !keep {
            continue;
        }
        retained += 1;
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
                        "net/minecraft/class_1792$class_9900".to_string(),
                        "net/minecraft/world/item/Item$NamedInner".to_string(),
                    ],
                    methods: Vec::new(),
                    fields: vec![FieldMapping {
                        desc: "Lnet/minecraft/class_1792;".to_string(),
                        names: vec!["field_27000".to_string(), "this$0".to_string()],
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
            build_tree_shaken_mappings_bin(&tiny, b"", &meta, None).expect("1.20 packaging must succeed");
        assert_eq!(retained, 2);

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

    #[test]
    fn validates_sdk_protocol_and_version_mismatch() {
        let ok_meta = ExtractedBinaryMetadata {
            protocol_version: Some(FLR_PROTOCOL_VERSION),
            sdk_version: Some("0.3.0".to_string()),
            ..Default::default()
        };
        assert_eq!(validate_sdk_metadata(&ok_meta, "0.3.0").unwrap(), None);

        let drift_meta = ExtractedBinaryMetadata {
            protocol_version: Some(FLR_PROTOCOL_VERSION),
            sdk_version: Some("0.2.4".to_string()),
            ..Default::default()
        };
        assert!(validate_sdk_metadata(&drift_meta, "0.3.0")
            .unwrap()
            .unwrap()
            .contains("0.2.4"));

        let bad_proto = ExtractedBinaryMetadata {
            protocol_version: Some(FLR_PROTOCOL_VERSION + 1),
            sdk_version: Some("0.9.0".to_string()),
            ..Default::default()
        };
        assert!(validate_sdk_metadata(&bad_proto, "0.3.0").is_err());
    }
}
