//! Zero-JVM shared core types for FLR v2.
//!
//! This crate has no Java/JNI runtime dependencies and provides shared schemas and parsers used by
//! `fabric-rs-sdk`, `fabric-rs-codegen`, `fabric-rs-macros`, and `cargo-fabric`:
//!
//! - [`manifest`]: `[package.metadata.fabric]` configuration parser plus `fabric.mod.json` / `*.mixins.json` models.
//! - [`metadata`]: `FLRMET02` binary linker metadata records and JNI symbol mangling helpers.
//! - [`descriptor`]: JVM field & method descriptor parsing (`JvmType`, `MethodDescriptor`, `remap_descriptor`).
//! - [`tiny`] & [`mojmap`]: Tiny v1/v2 and Mojang ProGuard mapping parsers and merger.
//! - [`access_widener`]: Access Widener parser and `named` → `intermediary` remapper.
//! - [`index`]: Compressed `.flridx` SDK index types built from Minecraft / Fabric JARs.

/// Fabric Access Widener (`accessWidener v2`) parser, serializer, and Intermediary remapper.
pub mod access_widener;
/// Compact zlib-compressed `FLRMAP02` runtime mapping payloads for obfuscated Minecraft versions.
pub mod compact_mappings;
/// JVM type & method descriptor parser and class/descriptor remapping helpers.
pub mod descriptor;
/// Compressed `.flridx` SDK class/method/field index schema built from target JARs.
pub mod index;
/// `[package.metadata.fabric]` `Cargo.toml` parser and `fabric.mod.json` / `mixins.json` output structs.
pub mod manifest;
/// `FLRMET02` linker metadata records and JNI identifier mangling utilities.
pub mod metadata;
/// Mojang ProGuard obfuscation mapping (`client_mappings.txt`) parser and Intermediary merger.
pub mod mojmap;
/// Reusable `.flridx` query, fuzzy search, and validation helpers.
pub mod query;
/// Streaming Tiny v1 and Tiny v2 mapping file parser and serializer.
pub mod tiny;

pub use access_widener::{AccessWidener, AccessWidenerEntry, AccessWidenerKind};
pub use compact_mappings::{CompactMappings, MAPPINGS_BIN_MAGIC};
pub use descriptor::{remap_descriptor, JvmType, MethodDescriptor};
pub use index::{ClassEntry, FieldEntry, MethodEntry, SdkIndex, SourceOrigin};
pub use manifest::{
    is_wrapper_supported_mc_version, java_version_for_mc, parse_mc_version_parts,
    parse_weekly_snapshot_year, BindingsConfig, BuildConfig, FabricManifest, FabricMixinsJson,
    FabricModJson, SourceFallbackMode, ToolchainConfig,
};
pub use metadata::{
    extract_metadata_from_bytes, jni_mangle_segment, jni_symbol_name, AccessWidenerRule,
    EntrypointMeta, ExtractedBinaryMetadata, MixinMeta, MixinMethodKind, MixinMethodMeta,
    ModMetadataRecord, SubclassConstructorMeta, SubclassMeta, SubclassMethodMeta,
    SubclassSuperCallMeta, FLR_PROTOCOL_VERSION, META_MAGIC_HEADER, SDK_CORE_VERSION,
};
pub use mojmap::{MappingMerger, Mojmap};
pub use tiny::{ClassMapping, FieldMapping, MethodMapping, TinyMappings};
