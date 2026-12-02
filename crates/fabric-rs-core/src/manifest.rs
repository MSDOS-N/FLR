//! `[package.metadata.fabric]` TOML parser and `fabric.mod.json` / `mixins.json` output schemas.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum SourceFallbackMode {
    #[default]
    None,
    Thin,
    SelfContained,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ToolchainConfig {
    #[serde(default = "default_mc_version")]
    pub mc_version: String,
    #[serde(default)]
    pub fabric_loader: Option<String>,
    #[serde(default)]
    pub fabric_api: Option<String>,
    #[serde(default)]
    pub mc_jar: Option<String>,
    #[serde(default)]
    pub fabric_api_jar: Option<String>,
    #[serde(default)]
    pub fabric_loader_jar: Option<String>,
    #[serde(default)]
    pub mappings: Option<String>,
}

fn default_mc_version() -> String {
    "26.3".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuildConfig {
    #[serde(default = "default_targets")]
    pub targets: Vec<String>,
    #[serde(default)]
    pub strict_targets: bool,
    #[serde(default)]
    pub source_fallback: SourceFallbackMode,
    #[serde(default)]
    pub java_version: Option<u16>,
    #[serde(default)]
    pub output_jar: Option<String>,
    #[serde(default)]
    pub vendor_sources: bool,
    #[serde(default)]
    pub dev_hot_reload: bool,
}

impl Default for BuildConfig {
    fn default() -> Self {
        Self {
            targets: default_targets(),
            strict_targets: false,
            source_fallback: SourceFallbackMode::None,
            java_version: None,
            output_jar: None,
            vendor_sources: false,
            dev_hot_reload: false,
        }
    }
}

fn default_targets() -> Vec<String> {
    vec![
        "x86_64-unknown-linux-gnu".to_string(),
        "aarch64-unknown-linux-gnu".to_string(),
        "riscv64gc-unknown-linux-gnu".to_string(),
        "x86_64-pc-windows-gnu".to_string(),
        "aarch64-pc-windows-msvc".to_string(),
        "x86_64-apple-darwin".to_string(),
        "aarch64-apple-darwin".to_string(),
    ]
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BindingsConfig {
    #[serde(default)]
    pub packages: Vec<String>,
    #[serde(default)]
    pub classes: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ContactInfo {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub homepage: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sources: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub issues: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
}

/// Complete `[package.metadata.fabric]` configuration parsed from a mod's `Cargo.toml`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FabricManifest {
    pub id: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub authors: Vec<String>,
    #[serde(default)]
    pub contributors: Vec<String>,
    #[serde(default)]
    pub license: Option<String>,
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub contact: Option<ContactInfo>,
    #[serde(default = "default_env")]
    pub environment: String,
    #[serde(default)]
    pub access_widener: Option<String>,
    #[serde(default)]
    pub depends: BTreeMap<String, String>,
    #[serde(default)]
    pub recommends: BTreeMap<String, String>,
    #[serde(default)]
    pub suggests: BTreeMap<String, String>,
    #[serde(default)]
    pub breaks: BTreeMap<String, String>,
    #[serde(default)]
    pub conflicts: BTreeMap<String, String>,
    #[serde(default)]
    pub custom: BTreeMap<String, serde_json::Value>,
    #[serde(default)]
    pub toolchain: ToolchainConfig,
    #[serde(default)]
    pub build: BuildConfig,
    #[serde(default)]
    pub bindings: BindingsConfig,
}

fn default_env() -> String {
    "*".to_string()
}

impl FabricManifest {
    /// Parses `[package.metadata.fabric]` from a `Cargo.toml` file, inheriting `[package]` defaults.
    pub fn from_cargo_toml(path: &Path) -> Result<(String, Self), String> {
        let content = std::fs::read_to_string(path)
            .map_err(|e| format!("Failed to read Cargo.toml at {path:?}: {e}"))?;
        Self::from_cargo_toml_str(&content)
    }

    pub fn from_cargo_toml_str(content: &str) -> Result<(String, Self), String> {
        let doc: toml::Value =
            toml::from_str(content).map_err(|e| format!("Invalid Cargo.toml TOML: {e}"))?;
        let pkg = doc
            .get("package")
            .ok_or_else(|| "Missing [package] in Cargo.toml".to_string())?;
        let pkg_name = pkg
            .get("name")
            .and_then(|v| v.as_str())
            .ok_or_else(|| "Missing [package].name".to_string())?
            .to_string();
        let pkg_version = pkg
            .get("version")
            .and_then(|v| v.as_str())
            .unwrap_or("0.1.0")
            .to_string();
        let pkg_desc = pkg
            .get("description")
            .and_then(|v| v.as_str())
            .map(str::to_string);
        let pkg_license = pkg
            .get("license")
            .and_then(|v| v.as_str())
            .map(str::to_string);
        let pkg_authors: Vec<String> = pkg
            .get("authors")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|x| x.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();

        let fabric_val = pkg
            .get("metadata")
            .and_then(|m| m.get("fabric"))
            .cloned()
            .unwrap_or_else(|| {
                let mut tbl = toml::map::Map::new();
                tbl.insert(
                    "id".to_string(),
                    toml::Value::String(pkg_name.replace('-', "_")),
                );
                toml::Value::Table(tbl)
            });

        let mut manifest: FabricManifest = fabric_val
            .try_into()
            .map_err(|e| format!("Invalid [package.metadata.fabric]: {e}"))?;

        if manifest.name.is_none() {
            manifest.name = Some(pkg_name.clone());
        }
        if manifest.version.is_none() {
            manifest.version = Some(pkg_version);
        }
        if manifest.description.is_none() {
            manifest.description = pkg_desc;
        }
        if manifest.license.is_none() {
            manifest.license = pkg_license;
        }
        if manifest.authors.is_empty() {
            manifest.authors = pkg_authors;
        }
        if !manifest.depends.contains_key("fabricloader") {
            manifest
                .depends
                .insert("fabricloader".to_string(), ">=0.16.0".to_string());
        }
        if !manifest.depends.contains_key("minecraft") && !manifest.toolchain.mc_version.is_empty() {
            manifest.depends.insert(
                "minecraft".to_string(),
                format!("~{}", manifest.toolchain.mc_version),
            );
        }

        Ok((pkg_name, manifest))
    }

    /// Returns a Java-identifier-safe clean mod id (`[a-z0-9_]`).
    pub fn clean_id(&self) -> String {
        self.id
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '_' {
                    c.to_ascii_lowercase()
                } else {
                    '_'
                }
            })
            .collect()
    }

    /// Infers the appropriate JVM classfile major version for the target Minecraft version if unset.
    pub fn target_java_version(&self) -> u16 {
        if let Some(v) = self.build.java_version {
            return v;
        }
        java_version_for_mc(&self.toolchain.mc_version)
    }
}

/// Parses a dotted Minecraft release or snapshot/pre-release string such as `"1.20.1"`,
/// `"1.21.4-pre1"`, or `"26.1-snapshot-1"` into numeric `(major, minor, patch)` components.
pub fn parse_mc_version_parts(mc: &str) -> Option<(u32, u32, u32)> {
    let base = mc.trim().split(['-', '+']).next()?.trim();
    let mut parts = base.split('.');
    let major = parts.next()?.parse::<u32>().ok()?;
    let minor = parts.next().and_then(|s| s.parse::<u32>().ok()).unwrap_or(0);
    let patch = parts.next().and_then(|s| s.parse::<u32>().ok()).unwrap_or(0);
    Some((major, minor, patch))
}

/// Parses legacy Mojang weekly snapshot identifiers (`"25w04a"`, `"24w14potato"`, etc.)
/// into `(year_2digit, week)`.
pub fn parse_weekly_snapshot_year(mc: &str) -> Option<(u32, u32)> {
    let s = mc.trim();
    let (year_str, rest) = s.split_once('w')?;
    if year_str.len() != 2 || !year_str.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let week_digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    if week_digits.is_empty() {
        return None;
    }
    Some((year_str.parse().ok()?, week_digits.parse().ok()?))
}

/// Determines the target Java bytecode major level (`8`, `16`, `17`, or `21`) for a Minecraft
/// release or snapshot string. MC `26.x+` runs on JDK 21/25 using Java 21 classfiles (major 65)
/// which also satisfy Sponge Mixin `JAVA_21` compatibility level.
pub fn java_version_for_mc(mc: &str) -> u16 {
    if let Some((year, week)) = parse_weekly_snapshot_year(mc) {
        return match year {
            24.. => 21, // 24w14a+ (1.20.5+ / 1.21 / 25w..) require Java 21
            22..=23 => 17,
            21 if week >= 19 => 16, // 21w19a+ requires Java 16
            _ => 8,
        };
    }

    if let Some((major, minor, patch)) = parse_mc_version_parts(mc) {
        if major >= 26 {
            return 21;
        }
        if major == 1 {
            return match minor {
                21.. => 21,
                20 if patch >= 5 => 21,
                18..=20 => 17,
                17 => 16,
                _ => 8,
            };
        }
    }

    // Fall back safely for unknown version formats (prefer modern Java 21 for unrecognized snapshots).
    21
}

/// Returns `true` when high-level `fabric_rs::api` wrappers target the given Minecraft version
/// (`1.20.1+`, `26.x+`, or `23w31a+` / `24w+` snapshots). Versions `< 1.20` are only supported at the
/// low-level JNI / Mixin / `#[subclass]` layer.
pub fn is_wrapper_supported_mc_version(mc: &str) -> bool {
    if let Some((year, week)) = parse_weekly_snapshot_year(mc) {
        return year > 23 || (year == 23 && week >= 12);
    }
    if let Some((major, minor, _)) = parse_mc_version_parts(mc) {
        return major >= 26 || (major == 1 && minor >= 20);
    }
    false
}

/// Converts a Rust target triple into `(platform_dir, cdylib_prefix, cdylib_ext)`.
pub fn triple_to_platform_parts(triple: &str) -> (&'static str, &'static str, &'static str) {
    let os = if triple.contains("windows") {
        "windows"
    } else if triple.contains("apple") || triple.contains("darwin") {
        "macos"
    } else {
        "linux"
    };
    let arch = if triple.contains("aarch64") || triple.contains("arm64") {
        "aarch64"
    } else if triple.contains("riscv64") {
        "riscv64"
    } else {
        "x86_64"
    };
    let platform = match (os, arch) {
        ("linux", "x86_64") => "linux-x86_64",
        ("linux", "aarch64") => "linux-aarch64",
        ("linux", "riscv64") => "linux-riscv64",
        ("windows", "x86_64") => "windows-x86_64",
        ("windows", "aarch64") => "windows-aarch64",
        ("macos", "x86_64") => "macos-x86_64",
        ("macos", "aarch64") => "macos-aarch64",
        _ => "linux-x86_64",
    };
    let (prefix, ext) = match os {
        "windows" => ("", "dll"),
        "macos" => ("lib", "dylib"),
        _ => ("lib", "so"),
    };
    (platform, prefix, ext)
}

pub fn host_target_triple() -> &'static str {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("linux", "x86_64") => "x86_64-unknown-linux-gnu",
        ("linux", "aarch64") => "aarch64-unknown-linux-gnu",
        ("linux", "riscv64") => "riscv64gc-unknown-linux-gnu",
        ("windows", "x86_64") => "x86_64-pc-windows-gnu",
        ("windows", "aarch64") => "aarch64-pc-windows-gnullvm",
        ("macos", "x86_64") => "x86_64-apple-darwin",
        ("macos", "aarch64") => "aarch64-apple-darwin",
        _ => "x86_64-unknown-linux-gnu",
    }
}

/// Output schema for `fabric.mod.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FabricModJson {
    #[serde(rename = "schemaVersion")]
    pub schema_version: u32,
    pub id: String,
    pub version: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub authors: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub contributors: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub contact: Option<ContactInfo>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub license: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    pub environment: String,
    pub entrypoints: HashMap<String, Vec<String>>,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub mixins: Vec<String>,
    #[serde(rename = "accessWidener", skip_serializing_if = "Option::is_none")]
    pub access_widener: Option<String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty", default)]
    pub depends: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty", default)]
    pub recommends: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty", default)]
    pub suggests: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty", default)]
    pub breaks: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty", default)]
    pub conflicts: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty", default)]
    pub custom: BTreeMap<String, serde_json::Value>,
}

/// Output schema for `<mod_id>.mixins.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FabricMixinsJson {
    pub required: bool,
    #[serde(rename = "minVersion")]
    pub min_version: String,
    pub package: String,
    #[serde(rename = "compatibilityLevel")]
    pub compatibility_level: String,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub mixins: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub client: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub server: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub refmap: Option<String>,
    pub injectors: FabricInjectorConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FabricInjectorConfig {
    #[serde(rename = "defaultRequire")]
    pub default_require: i32,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_build_config_uses_no_source_fallback_and_extended_targets() {
        let cfg = BuildConfig::default();
        assert_eq!(cfg.source_fallback, SourceFallbackMode::None);
        assert!(cfg.targets.contains(&"aarch64-pc-windows-msvc".to_string()));
        assert!(cfg.targets.contains(&"riscv64gc-unknown-linux-gnu".to_string()));
        assert_eq!(
            triple_to_platform_parts("riscv64gc-unknown-linux-gnu"),
            ("linux-riscv64", "lib", "so")
        );
        assert_eq!(
            triple_to_platform_parts("aarch64-pc-windows-msvc"),
            ("windows-aarch64", "", "dll")
        );
    }

    #[test]
    fn java_version_and_wrapper_support_cover_snapshots_and_legacy() {
        assert_eq!(java_version_for_mc("1.16.5"), 8);
        assert_eq!(java_version_for_mc("1.17.1"), 16);
        assert_eq!(java_version_for_mc("1.20.1"), 17);
        assert_eq!(java_version_for_mc("1.20.5"), 21);
        assert_eq!(java_version_for_mc("1.21.4-pre1"), 21);
        assert_eq!(java_version_for_mc("26.3"), 21);
        assert_eq!(java_version_for_mc("26.1-snapshot-1"), 21);
        assert_eq!(java_version_for_mc("25w04a"), 21);
        assert_eq!(java_version_for_mc("23w31a"), 17);
        assert_eq!(java_version_for_mc("21w19a"), 16);

        assert!(!is_wrapper_supported_mc_version("1.19.4"));
        assert!(is_wrapper_supported_mc_version("1.20.1"));
        assert!(is_wrapper_supported_mc_version("25w04a"));
        assert!(is_wrapper_supported_mc_version("26.3"));
    }
}
