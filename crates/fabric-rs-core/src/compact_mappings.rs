//! Compact, zlib-compressed binary mappings (`FLRMAP02`) bundled for obfuscated MC versions (`<= 1.21.11`).

use std::collections::HashMap;
use std::io::{Read, Write};

use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use flate2::Compression;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::tiny::TinyMappings;

/// Magic header identifying tree-shaken `fabric_rs_mappings.bin` payloads.
pub const MAPPINGS_BIN_MAGIC: &[u8; 8] = b"FLRMAP02";

/// Tree-shaken or full `named <-> intermediary` lookup tables bundled inside mod JARs
/// targeting obfuscated Minecraft releases (`1.20.x–1.21.x`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CompactMappings {
    pub class_map: HashMap<String, String>,
    pub method_map: HashMap<(String, String, String), String>,
    pub field_map: HashMap<(String, String), String>,
}

#[derive(Serialize)]
struct CompactMappingsWireRef<'a> {
    class_map: &'a HashMap<String, String>,
    method_map: Vec<(&'a str, &'a str, &'a str, &'a str)>,
    field_map: Vec<(&'a str, &'a str, &'a str)>,
}

#[derive(Deserialize)]
struct CompactMappingsWireOwned {
    #[serde(default)]
    class_map: HashMap<String, String>,
    #[serde(default)]
    method_map: Vec<(String, String, String, String)>,
    #[serde(default)]
    field_map: Vec<(String, String, String)>,
}

impl Serialize for CompactMappings {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut method_map: Vec<(&str, &str, &str, &str)> = self
            .method_map
            .iter()
            .map(|((owner, name, desc), inter)| {
                (owner.as_str(), name.as_str(), desc.as_str(), inter.as_str())
            })
            .collect();
        method_map.sort_unstable();

        let mut field_map: Vec<(&str, &str, &str)> = self
            .field_map
            .iter()
            .map(|((owner, name), inter)| (owner.as_str(), name.as_str(), inter.as_str()))
            .collect();
        field_map.sort_unstable();

        CompactMappingsWireRef {
            class_map: &self.class_map,
            method_map,
            field_map,
        }
        .serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for CompactMappings {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let wire = CompactMappingsWireOwned::deserialize(deserializer)?;
        let method_map = wire
            .method_map
            .into_iter()
            .map(|(owner, name, desc, inter)| ((owner, name, desc), inter))
            .collect();
        let field_map = wire
            .field_map
            .into_iter()
            .map(|(owner, name, inter)| ((owner, name), inter))
            .collect();
        Ok(Self {
            class_map: wire.class_map,
            method_map,
            field_map,
        })
    }
}

impl CompactMappings {
    /// Builds a complete lookup table from merged `intermediary` (idx 0) and `named` (idx 1) `TinyMappings`.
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

    /// Serializes and zlib-compresses this mapping table with the `FLRMAP02` magic header.
    pub fn encode_bin(&self) -> Result<Vec<u8>, String> {
        let json = serde_json::to_vec(self).map_err(|e| format!("Failed to serialize mappings: {e}"))?;
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
        encoder
            .write_all(&json)
            .map_err(|e| format!("Failed to compress mappings: {e}"))?;
        let compressed = encoder
            .finish()
            .map_err(|e| format!("Failed to finish mappings compression: {e}"))?;

        let mut out = Vec::with_capacity(MAPPINGS_BIN_MAGIC.len() + compressed.len());
        out.extend_from_slice(MAPPINGS_BIN_MAGIC);
        out.extend_from_slice(&compressed);
        Ok(out)
    }

    /// Decompresses and parses an `FLRMAP02` `fabric_rs_mappings.bin` payload.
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrips_populated_tuple_keyed_maps() {
        let mut mappings = CompactMappings::default();
        mappings.class_map.insert(
            "net/minecraft/world/item/Item".to_string(),
            "net/minecraft/class_1792".to_string(),
        );
        mappings.method_map.insert(
            (
                "net/minecraft/world/item/Item".to_string(),
                "getDescriptionId".to_string(),
                "()Ljava/lang/String;".to_string(),
            ),
            "method_7876".to_string(),
        );
        mappings.field_map.insert(
            (
                "net/minecraft/world/item/Item".to_string(),
                "maxStackSize".to_string(),
            ),
            "field_8013".to_string(),
        );

        let bin = mappings.encode_bin().expect("encode_bin must serialize tuple keys cleanly");
        let decoded = CompactMappings::decode(&bin).expect("decode must roundtrip FLRMAP02");
        assert_eq!(decoded, mappings);
    }
}
