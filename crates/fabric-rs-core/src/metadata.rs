//! `FLRMET02` linker metadata records and JNI symbol name mangling.

use std::collections::HashSet;
use std::hash::{Hash, Hasher};

use serde::{Deserialize, Serialize};

use crate::access_widener::AccessWidenerKind;

pub const META_MAGIC_HEADER: &[u8; 8] = b"FLRMET02";

/// Escapes a Java package/class/method identifier segment according to the JNI specification
/// (`_` -> `_1`, `/` or `.` -> `_`).
pub fn jni_mangle_segment(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for ch in s.chars() {
        match ch {
            '_' => out.push_str("_1"),
            '/' | '.' => out.push('_'),
            '$' => out.push_str("_00024"),
            other => out.push(other),
        }
    }
    out
}

/// Computes the exact `extern "system"` JNI C symbol name for a static method on `internal_class`.
pub fn jni_symbol_name(internal_class: &str, method_name: &str) -> String {
    format!(
        "Java_{}_{}",
        jni_mangle_segment(internal_class),
        jni_mangle_segment(method_name)
    )
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct EntrypointMeta {
    /// Entrypoint key in `fabric.mod.json` (`"main"`, `"client"`, `"server"`, `"preLaunch"`, etc.).
    pub entry_type: String,
    /// Exported JNI symbol name on the Rust cdylib (`Java_...`).
    pub jni_symbol: String,
    /// Java method name on `RustBootstrap` implementing this entrypoint (`onInitialize`, etc.).
    pub rust_fn: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MixinMethodKind {
    Inject,
    Redirect,
    ModifyArg,
    ModifyVariable,
    ModifyReturnValue,
    WrapOperation,
    Accessor,
    Invoker,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct MixinMethodMeta {
    pub kind: MixinMethodKind,
    pub rust_fn_name: String,
    pub target_method: String,
    pub target_desc: String,
    pub at: String,
    pub at_value: Option<String>,
    pub cancellable: bool,
    pub jni_symbol: String,
    pub field_name: Option<String>,
    #[serde(default)]
    pub arg_index: Option<i32>,
    #[serde(default)]
    pub ordinal: Option<i32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct MixinMeta {
    pub mixin_class: String,
    pub target_class: String,
    pub priority: i32,
    #[serde(default = "default_env_side")]
    pub side: String, // "common" | "client" | "server"
    #[serde(default = "default_true")]
    pub remap: bool,
    pub methods: Vec<MixinMethodMeta>,
}

fn default_env_side() -> String {
    "common".to_string()
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SubclassConstructorMeta {
    /// Superclass constructor JVM descriptor, e.g. `(Lnet/minecraft/world/level/block/state/BlockBehaviour$Properties;)V`.
    pub descriptor: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SubclassMethodMeta {
    pub method_name: String,
    pub descriptor: String,
    pub jni_symbol: String,
    #[serde(default)]
    pub is_static: bool,
    #[serde(default)]
    pub pass_super_handle: bool,
    #[serde(default)]
    pub signature: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SubclassSuperCallMeta {
    /// Synthetic public bridge method generated on the subclass, e.g. `flrSuper_loadAdditional`.
    pub bridge_name: String,
    /// Superclass method name (Mojang named), e.g. `loadAdditional`.
    pub method_name: String,
    /// Superclass JVM method descriptor (Mojang named).
    pub descriptor: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SubclassMeta {
    /// Internal or dotted Java class name to synthesize, relative or absolute.
    pub java_class_name: String,
    /// Superclass internal or dotted name (`net/minecraft/world/level/block/Block`).
    pub super_class: String,
    #[serde(default)]
    pub interfaces: Vec<String>,
    #[serde(default)]
    pub constructors: Vec<SubclassConstructorMeta>,
    #[serde(default)]
    pub methods: Vec<SubclassMethodMeta>,
    #[serde(default)]
    pub super_calls: Vec<SubclassSuperCallMeta>,
    /// Whether instances store a `long flrHandle` field.
    #[serde(default = "default_true")]
    pub has_rust_handle: bool,
    /// Optional JVM Generics `Signature` attribute for the generated class.
    #[serde(default)]
    pub signature: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct AccessWidenerRule {
    pub access: String, // "accessible" | "extendable" | "mutable"
    pub target_kind: String, // "class" | "method" | "field"
    pub owner: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub descriptor: Option<String>,
}

impl AccessWidenerRule {
    pub fn parsed_access(&self) -> Result<AccessWidenerKind, String> {
        AccessWidenerKind::parse(&self.access)
    }
}

/// Binary protocol version for `FLRMET02` metadata sections and loader/bridge contracts.
pub const FLR_PROTOCOL_VERSION: u16 = 3;
/// Compile-time crate version of `fabric-rs-core`.
pub const SDK_CORE_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Tagged record stored inside compiled binaries' `.flr_meta` linker section.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", content = "data")]
pub enum ModMetadataRecord {
    Entrypoint(EntrypointMeta),
    Mixin(MixinMeta),
    Subclass(SubclassMeta),
    AccessWidener(AccessWidenerRule),
    UsesDynamicBridge,
    JavaClassRef(String),
    /// Embedded SDK / protocol version compatibility record.
    SdkMeta {
        protocol_version: u16,
        sdk_version: String,
    },
}

impl ModMetadataRecord {
    pub fn encode_section_blob(&self) -> Vec<u8> {
        let json = serde_json::to_vec(self).expect("Failed to serialize ModMetadataRecord");
        let mut out = Vec::with_capacity(META_MAGIC_HEADER.len() + 4 + json.len());
        out.extend_from_slice(META_MAGIC_HEADER);
        out.extend_from_slice(&(json.len() as u32).to_le_bytes());
        out.extend_from_slice(&json);
        out
    }

    pub fn deterministic_hash(&self) -> u64 {
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        self.hash(&mut hasher);
        hasher.finish()
    }
}

#[derive(Debug, Clone, Default)]
pub struct ExtractedBinaryMetadata {
    pub entrypoints: Vec<EntrypointMeta>,
    pub mixins: Vec<MixinMeta>,
    pub subclasses: Vec<SubclassMeta>,
    pub access_wideners: Vec<AccessWidenerRule>,
    pub uses_dynamic_bridge: bool,
    pub referenced_classes: Vec<String>,
    pub protocol_version: Option<u16>,
    pub sdk_version: Option<String>,
}

/// Scans raw section or binary bytes for `FLRMET02` length-prefixed JSON records.
pub fn extract_metadata_from_bytes(bytes: &[u8]) -> ExtractedBinaryMetadata {
    let mut meta = ExtractedBinaryMetadata::default();
    let mut seen_records: HashSet<ModMetadataRecord> = HashSet::new();
    let mut offset = 0;

    while offset + META_MAGIC_HEADER.len() + 4 <= bytes.len() {
        if &bytes[offset..offset + META_MAGIC_HEADER.len()] == META_MAGIC_HEADER {
            let len_start = offset + META_MAGIC_HEADER.len();
            let len = u32::from_le_bytes(bytes[len_start..len_start + 4].try_into().unwrap()) as usize;
            let payload_start = len_start + 4;
            if payload_start + len <= bytes.len() && len <= 1024 * 1024
                && let Ok(record) =
                    serde_json::from_slice::<ModMetadataRecord>(&bytes[payload_start..payload_start + len])
                {
                    if seen_records.insert(record.clone()) {
                        match record {
                            ModMetadataRecord::Entrypoint(ep) => meta.entrypoints.push(ep),
                            ModMetadataRecord::Mixin(mx) => meta.mixins.push(mx),
                            ModMetadataRecord::Subclass(sub) => meta.subclasses.push(sub),
                            ModMetadataRecord::AccessWidener(aw) => meta.access_wideners.push(aw),
                            ModMetadataRecord::UsesDynamicBridge => meta.uses_dynamic_bridge = true,
                            ModMetadataRecord::JavaClassRef(cls) => meta.referenced_classes.push(cls),
                            ModMetadataRecord::SdkMeta {
                                protocol_version,
                                sdk_version,
                            } => {
                                meta.protocol_version = Some(protocol_version);
                                meta.sdk_version = Some(sdk_version);
                            }
                        }
                    }
                    offset = payload_start + len;
                    continue;
                }
        }
        offset += 1;
    }

    meta
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrips_metadata_records() {
        let ep = ModMetadataRecord::Entrypoint(EntrypointMeta {
            entry_type: "main".to_string(),
            jni_symbol: "Java_dev_fabricrs_mod_test_RustBootstrap_nativeInit".to_string(),
            rust_fn: "init".to_string(),
        });
        let bridge = ModMetadataRecord::UsesDynamicBridge;
        let sdk = ModMetadataRecord::SdkMeta {
            protocol_version: FLR_PROTOCOL_VERSION,
            sdk_version: SDK_CORE_VERSION.to_string(),
        };
        let mut blob = Vec::new();
        blob.extend_from_slice(&ep.encode_section_blob());
        blob.extend_from_slice(b"PADDING_BYTES");
        blob.extend_from_slice(&bridge.encode_section_blob());
        blob.extend_from_slice(&sdk.encode_section_blob());

        let extracted = extract_metadata_from_bytes(&blob);
        assert_eq!(extracted.entrypoints.len(), 1);
        assert!(extracted.uses_dynamic_bridge);
        assert_eq!(extracted.protocol_version, Some(FLR_PROTOCOL_VERSION));
        assert_eq!(extracted.sdk_version.as_deref(), Some(SDK_CORE_VERSION));
    }
}
