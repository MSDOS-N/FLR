//! Compressed `.flridx` SDK class/member index format built from target JARs.

use std::collections::{BTreeMap, HashSet, VecDeque};
use std::fs;
use std::io::{Read, Write};
use std::path::Path;

use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use flate2::Compression;
use serde::{Deserialize, Serialize};

pub const INDEX_MAGIC: &[u8; 8] = b"FLRIDX02";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SourceOrigin {
    Minecraft,
    FabricLoader,
    FabricApi,
    Dependency,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MethodEntry {
    /// Human/Mojang named method name (e.g. `getDescriptionId`, `<init>`).
    pub name: String,
    /// Runtime method name (intermediary on <=1.21.11, identical to `name` on unobfuscated 26.x+).
    pub runtime_name: String,
    /// JVM descriptor in named namespace.
    pub descriptor: String,
    /// JVM descriptor in runtime namespace.
    pub runtime_descriptor: String,
    pub access_flags: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signature: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FieldEntry {
    pub name: String,
    pub runtime_name: String,
    pub descriptor: String,
    pub runtime_descriptor: String,
    pub access_flags: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClassEntry {
    /// Internal named class name (e.g. `net/minecraft/world/item/Item`).
    pub name: String,
    /// Runtime internal class name (e.g. `net/minecraft/class_1792` or same as `name`).
    pub runtime_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub super_name: Option<String>,
    #[serde(default)]
    pub interfaces: Vec<String>,
    pub access_flags: u16,
    #[serde(default)]
    pub methods: Vec<MethodEntry>,
    #[serde(default)]
    pub fields: Vec<FieldEntry>,
    pub origin: SourceOrigin,
}

/// Cached SDK index across Minecraft, Fabric Loader, and Fabric API JARs for a specific version tuple.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SdkIndex {
    pub mc_version: String,
    pub fabric_loader_version: String,
    pub fabric_api_version: String,
    pub is_obfuscated: bool,
    pub java_classfile_major: u16,
    /// Map keyed by internal named class name (`net/minecraft/...`).
    pub classes: BTreeMap<String, ClassEntry>,
}

impl SdkIndex {
    pub fn new(
        mc_version: impl Into<String>,
        fabric_loader_version: impl Into<String>,
        fabric_api_version: impl Into<String>,
        is_obfuscated: bool,
        java_classfile_major: u16,
    ) -> Self {
        Self {
            mc_version: mc_version.into(),
            fabric_loader_version: fabric_loader_version.into(),
            fabric_api_version: fabric_api_version.into(),
            is_obfuscated,
            java_classfile_major,
            classes: BTreeMap::new(),
        }
    }

    /// Finds a class by either `.` or `/` separated named or runtime internal name.
    pub fn find_class(&self, name: &str) -> Option<&ClassEntry> {
        let norm = name.replace('.', "/");
        if let Some(entry) = self.classes.get(&norm) {
            return Some(entry);
        }
        self.classes.values().find(|c| c.runtime_name == norm)
    }

    /// Walks class hierarchy (`super_name` and `interfaces`) to resolve a method by name and optional descriptor.
    pub fn resolve_method(
        &self,
        owner: &str,
        method_name: &str,
        descriptor: Option<&str>,
    ) -> Option<(&ClassEntry, &MethodEntry)> {
        let mut queue = VecDeque::new();
        let mut visited = HashSet::new();
        queue.push_back(owner.replace('.', "/"));

        while let Some(curr_name) = queue.pop_front() {
            if !visited.insert(curr_name.clone()) {
                continue;
            }
            if let Some(cls) = self.find_class(&curr_name) {
                for m in &cls.methods {
                    if m.name == method_name || m.runtime_name == method_name {
                        if let Some(want_desc) = descriptor {
                            if m.descriptor == want_desc || m.runtime_descriptor == want_desc {
                                return Some((cls, m));
                            }
                        } else {
                            return Some((cls, m));
                        }
                    }
                }
                if let Some(sup) = &cls.super_name {
                    queue.push_back(sup.clone());
                }
                for iface in &cls.interfaces {
                    queue.push_back(iface.clone());
                }
            }
        }
        None
    }

    /// Walks class hierarchy to resolve a field by name.
    pub fn resolve_field(&self, owner: &str, field_name: &str) -> Option<(&ClassEntry, &FieldEntry)> {
        let mut queue = VecDeque::new();
        let mut visited = HashSet::new();
        queue.push_back(owner.replace('.', "/"));

        while let Some(curr_name) = queue.pop_front() {
            if !visited.insert(curr_name.clone()) {
                continue;
            }
            if let Some(cls) = self.find_class(&curr_name) {
                for f in &cls.fields {
                    if f.name == field_name || f.runtime_name == field_name {
                        return Some((cls, f));
                    }
                }
                if let Some(sup) = &cls.super_name {
                    queue.push_back(sup.clone());
                }
                for iface in &cls.interfaces {
                    queue.push_back(iface.clone());
                }
            }
        }
        None
    }

    /// Serializes the index into `FLRIDX02` + zlib-compressed bytes.
    pub fn encode(&self) -> Result<Vec<u8>, String> {
        let json = serde_json::to_vec(self).map_err(|e| format!("SdkIndex serialize error: {e}"))?;
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::fast());
        encoder
            .write_all(&json)
            .map_err(|e| format!("SdkIndex compression error: {e}"))?;
        let compressed = encoder
            .finish()
            .map_err(|e| format!("SdkIndex finish error: {e}"))?;
        let mut out = Vec::with_capacity(INDEX_MAGIC.len() + compressed.len());
        out.extend_from_slice(INDEX_MAGIC);
        out.extend_from_slice(&compressed);
        Ok(out)
    }

    /// Decodes `FLRIDX02` bytes back into `SdkIndex`.
    pub fn decode(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() < INDEX_MAGIC.len() || &bytes[..INDEX_MAGIC.len()] != INDEX_MAGIC {
            return Err("Invalid .flridx header (expected FLRIDX02)".to_string());
        }
        let mut decoder = ZlibDecoder::new(&bytes[INDEX_MAGIC.len()..]);
        let mut json = Vec::new();
        decoder
            .read_to_end(&mut json)
            .map_err(|e| format!("SdkIndex decompression error: {e}"))?;
        serde_json::from_slice(&json).map_err(|e| format!("SdkIndex deserialize error: {e}"))
    }

    pub fn save_to_file(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Failed to create index dir {parent:?}: {e}"))?;
        }
        let bytes = self.encode()?;
        fs::write(path, bytes).map_err(|e| format!("Failed to write index {path:?}: {e}"))
    }

    pub fn load_from_file(path: &Path) -> Result<Self, String> {
        let bytes = fs::read(path).map_err(|e| format!("Failed to read index {path:?}: {e}"))?;
        Self::decode(&bytes)
    }
}
