use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::process::Command;

use fabric_rs_codegen::build_sdk_index_from_jars;
use fabric_rs_core::index::{SdkIndex, SourceOrigin};
use fabric_rs_core::manifest::FabricManifest;
use fabric_rs_core::mojmap::{MappingMerger, Mojmap};
use fabric_rs_core::tiny::TinyMappings;
use serde_json::Value;
use zip::ZipArchive;

use crate::{prism_launcher_base_dir, CliReporter, ToolchainEvent, ToolchainReporter};

pub fn flr_cache_root() -> PathBuf {
    if let Ok(home) = std::env::var("HOME") {
        PathBuf::from(home).join(".cache").join("flr")
    } else {
        PathBuf::from(".flr").join("cache")
    }
}

pub fn index_cache_path(mc_version: &str) -> PathBuf {
    flr_cache_root()
        .join("index")
        .join(format!("mc_{mc_version}.flridx"))
}

pub fn mappings_cache_path(mc_version: &str) -> PathBuf {
    flr_cache_root()
        .join("mappings")
        .join(mc_version)
        .join("mappings.tiny")
}

fn curl_bytes(url: &str) -> Result<Vec<u8>, String> {
    let out = Command::new("curl")
        .args(["-fsSL", "--connect-timeout", "15", url])
        .output()
        .map_err(|e| format!("Failed to invoke curl for {url}: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "HTTP fetch failed for {url}: {}",
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    Ok(out.stdout)
}

#[derive(Debug, Clone, Default)]
pub struct DiscoveredToolchain {
    pub mc_jar: Option<PathBuf>,
    pub fabric_loader_jar: Option<PathBuf>,
    pub fabric_api_jar: Option<PathBuf>,
    pub extra_jars: Vec<PathBuf>,
}

fn find_matching_jar(dir: &Path, prefix: &str, needle: &str) -> Option<PathBuf> {
    let entries = fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|s| s.to_str()) == Some("jar") {
            let name = path.file_name()?.to_string_lossy();
            if name.starts_with(prefix) && (needle.is_empty() || name.contains(needle)) {
                return Some(path);
            }
        }
    }
    None
}

fn walk_find_jar(root: &Path, filename_contains: &str) -> Option<PathBuf> {
    for entry in walkdir::WalkDir::new(root).max_depth(6).into_iter().flatten() {
        let p = entry.path();
        if p.extension().and_then(|s| s.to_str()) == Some("jar")
            && let Some(name) = p.file_name().and_then(|s| s.to_str())
                && name.contains(filename_contains) {
                    return Some(p.to_path_buf());
                }
    }
    None
}

/// Discovers Minecraft, Fabric Loader, and Fabric API JARs from explicit overrides,
/// workspace/parent `Test_server` / `.fabric`, Prism Launcher instances, or local caches.
pub fn discover_jars(
    manifest_dir: &Path,
    manifest: &FabricManifest,
    server_override: Option<&Path>,
    prism_override: Option<&str>,
) -> DiscoveredToolchain {
    let mut found = DiscoveredToolchain::default();
    let mc = &manifest.toolchain.mc_version;

    if let Some(ref p) = manifest.toolchain.mc_jar {
        let pb = PathBuf::from(p);
        found.mc_jar = Some(if pb.is_relative() { manifest_dir.join(pb) } else { pb });
    }
    if let Some(ref p) = manifest.toolchain.fabric_api_jar {
        let pb = PathBuf::from(p);
        found.fabric_api_jar = Some(if pb.is_relative() { manifest_dir.join(pb) } else { pb });
    }
    if let Some(ref p) = manifest.toolchain.fabric_loader_jar {
        let pb = PathBuf::from(p);
        found.fabric_loader_jar = Some(if pb.is_relative() { manifest_dir.join(pb) } else { pb });
    }

    let mut candidate_roots: Vec<PathBuf> = Vec::new();
    if let Some(s) = server_override {
        candidate_roots.push(s.to_path_buf());
    }
    let mut cur = Some(manifest_dir);
    for _ in 0..4 {
        if let Some(dir) = cur {
            candidate_roots.push(dir.to_path_buf());
            candidate_roots.push(dir.join("Test_server"));
            candidate_roots.push(dir.join("test_server"));
            cur = dir.parent();
        }
    }

    for root in &candidate_roots {
        if !root.is_dir() {
            continue;
        }
        if found.mc_jar.is_none() {
            let remapped_root = root.join(".fabric").join("remappedJars");
            if remapped_root.is_dir()
                && let Ok(entries) = fs::read_dir(&remapped_root) {
                    for entry in entries.flatten() {
                        let p = entry.path();
                        let name = entry.file_name().to_string_lossy().to_string();
                        if p.is_dir() && name.starts_with(&format!("minecraft-{mc}"))
                            && let Some(j) = walk_find_jar(&p, "-intermediary.jar") {
                                found.mc_jar = Some(j);
                                break;
                            }
                    }
                }
        }
        if found.mc_jar.is_none() {
            let direct = root.join("versions").join(mc).join(format!("server-{mc}.jar"));
            if direct.is_file() {
                found.mc_jar = Some(direct);
            } else {
                let dot_fab = root.join(".fabric").join("server").join(format!("{mc}-server.jar"));
                if dot_fab.is_file() {
                    found.mc_jar = Some(dot_fab);
                }
            }
        }
        if found.fabric_api_jar.is_none() {
            let mods_dir = root.join("mods");
            if let Some(j) = find_matching_jar(&mods_dir, "fabric-api-", mc)
                .or_else(|| find_matching_jar(&mods_dir, "fabric-api-", ""))
            {
                found.fabric_api_jar = Some(j);
            }
        }
        if found.fabric_loader_jar.is_none() {
            let libs_dir = root.join("libraries").join("net").join("fabricmc").join("fabric-loader");
            if libs_dir.is_dir()
                && let Some(j) = walk_find_jar(&libs_dir, "fabric-loader-") {
                    found.fabric_loader_jar = Some(j);
                }
        }
        // Check brigadier + mixin jars for rich type resolution in bind_class!
        let libs_root = root.join("libraries");
        if libs_root.is_dir()
            && let Some(brig) = walk_find_jar(&libs_root.join("com/mojang"), "brigadier-")
                && !found.extra_jars.contains(&brig) {
                    found.extra_jars.push(brig);
                }
    }

    // Check Prism Launcher instance if present (cross-platform)
    if let Some(prism_base) = prism_launcher_base_dir() {
        let inst_name = prism_override.unwrap_or(mc);
        let inst_mods = prism_base.join("instances").join(inst_name).join("minecraft/mods");
        if found.fabric_api_jar.is_none() && inst_mods.is_dir() {
            found.fabric_api_jar = find_matching_jar(&inst_mods, "fabric-api-", mc);
        }
        let prism_libs = prism_base.join("libraries");
        if found.mc_jar.is_none() {
            let client_jar = prism_libs
                .join("com/mojang/minecraft")
                .join(mc)
                .join(format!("minecraft-{mc}-client.jar"));
            if client_jar.is_file() {
                found.mc_jar = Some(client_jar);
            }
        }
        if found.fabric_loader_jar.is_none() && prism_libs.join("net/fabricmc/fabric-loader").is_dir() {
            found.fabric_loader_jar =
                walk_find_jar(&prism_libs.join("net/fabricmc/fabric-loader"), "fabric-loader-");
        }
    }

    found
}

/// Resolves a Minecraft version or snapshot identifier (`1.20.1`, `25w04a`, `26.1-snapshot-1`,
/// `26.3`, etc.) to its version package URL in Mojang Piston-Meta `version_manifest_v2.json`.
pub fn resolve_version_url_from_piston_json(
    manifest_json: &Value,
    mc_version: &str,
) -> Result<String, String> {
    let versions = manifest_json["versions"]
        .as_array()
        .ok_or_else(|| "Piston-Meta manifest missing `versions` array".to_string())?;
    if let Some(url) = versions
        .iter()
        .find(|v| v["id"].as_str() == Some(mc_version))
        .and_then(|v| v["url"].as_str())
    {
        return Ok(url.to_string());
    }
    let needle_low = mc_version.to_ascii_lowercase();
    if let Some(url) = versions
        .iter()
        .find(|v| {
            v["id"]
                .as_str()
                .map(|id| id.to_ascii_lowercase() == needle_low)
                .unwrap_or(false)
        })
        .and_then(|v| v["url"].as_str())
    {
        return Ok(url.to_string());
    }
    Err(format!(
        "Minecraft version or snapshot '{mc_version}' not found in Mojang Piston-Meta"
    ))
}

/// Downloads Minecraft server/client JAR and mappings from Mojang Piston-Meta + Fabric Maven if absent locally.
fn download_mc_jar_if_missing(mc_version: &str) -> Result<PathBuf, String> {
    let dest = flr_cache_root()
        .join("jars")
        .join(mc_version)
        .join(format!("minecraft-{mc_version}.jar"));
    if dest.is_file() {
        return Ok(dest);
    }
    println!(">>> [sync] Downloading Minecraft {mc_version} JAR from Mojang Piston-Meta...");
    let manifest_bytes = curl_bytes("https://piston-meta.mojang.com/mc/game/version_manifest_v2.json")?;
    let manifest_json: Value =
        serde_json::from_slice(&manifest_bytes).map_err(|e| format!("Piston-Meta JSON error: {e}"))?;
    let ver_url = resolve_version_url_from_piston_json(&manifest_json, mc_version)?;
    let pkg_bytes = curl_bytes(&ver_url)?;
    let pkg_json: Value = serde_json::from_slice(&pkg_bytes).map_err(|e| e.to_string())?;
    let jar_url = pkg_json["downloads"]["client"]["url"]
        .as_str()
        .or_else(|| pkg_json["downloads"]["server"]["url"].as_str())
        .ok_or_else(|| format!("No client/server JAR URL for MC {mc_version}"))?;
    let jar_bytes = curl_bytes(jar_url)?;
    if let Some(p) = dest.parent() {
        fs::create_dir_all(p).map_err(|e| e.to_string())?;
    }
    fs::write(&dest, jar_bytes).map_err(|e| e.to_string())?;
    Ok(dest)
}

fn download_fabric_loader_jar_if_missing(loader_ver: Option<&str>) -> Result<PathBuf, String> {
    let ver = loader_ver.unwrap_or("0.20.1");
    let dest = flr_cache_root()
        .join("jars")
        .join("fabric-loader")
        .join(format!("fabric-loader-{ver}.jar"));
    if dest.is_file() {
        return Ok(dest);
    }
    let url = format!(
        "https://maven.fabricmc.net/net/fabricmc/fabric-loader/{ver}/fabric-loader-{ver}.jar"
    );
    println!(">>> [sync] Downloading Fabric Loader {ver}...");
    let bytes = curl_bytes(&url)?;
    if let Some(p) = dest.parent() {
        fs::create_dir_all(p).map_err(|e| e.to_string())?;
    }
    fs::write(&dest, bytes).map_err(|e| e.to_string())?;
    Ok(dest)
}

/// Fetches or reads cached merged `TinyMappings` (`intermediary <-> named`) for obfuscated MC versions (`<= 1.21.11`).
/// Returns `Ok(None)` automatically for unobfuscated versions (`26.x+`).
pub fn get_or_fetch_mappings_for_mc(mc_version: &str) -> Result<Option<TinyMappings>, String> {
    if let Some((major, _, _)) = fabric_rs_core::parse_mc_version_parts(mc_version)
        && major >= 26 {
            return Ok(None);
        }

    let cached = mappings_cache_path(mc_version);
    if cached.is_file() {
        let content = fs::read_to_string(&cached).map_err(|e| e.to_string())?;
        return TinyMappings::parse(&content).map(Some);
    }

    println!(">>> [mappings] Fetching Mojmap + Fabric Intermediary for MC {mc_version}...");
    let manifest_bytes = curl_bytes("https://piston-meta.mojang.com/mc/game/version_manifest_v2.json")?;
    let manifest_json: Value = serde_json::from_slice(&manifest_bytes).map_err(|e| e.to_string())?;
    let ver_url = resolve_version_url_from_piston_json(&manifest_json, mc_version)?;
    let pkg_bytes = curl_bytes(&ver_url)?;
    let pkg_json: Value = serde_json::from_slice(&pkg_bytes).map_err(|e| e.to_string())?;
    let Some(mojmap_url) = pkg_json["downloads"]["client_mappings"]["url"].as_str() else {
        // No obfuscation mappings published -> unobfuscated release!
        return Ok(None);
    };
    let mojmap_str = String::from_utf8(curl_bytes(mojmap_url)?).map_err(|e| e.to_string())?;
    let mojmap = Mojmap::parse(&mojmap_str)?;

    let inter_url = format!(
        "https://maven.fabricmc.net/net/fabricmc/intermediary/{mc_version}/intermediary-{mc_version}-v2.jar"
    );
    let inter_bytes = curl_bytes(&inter_url)?;
    let mut archive = ZipArchive::new(Cursor::new(inter_bytes)).map_err(|e| e.to_string())?;
    let mut tiny_file = archive
        .by_name("mappings/mappings.tiny")
        .map_err(|e| format!("mappings/mappings.tiny missing in intermediary jar: {e}"))?;
    let mut tiny_str = String::new();
    std::io::Read::read_to_string(&mut tiny_file, &mut tiny_str).map_err(|e| e.to_string())?;
    let inter = TinyMappings::parse(&tiny_str)?;

    let merged = MappingMerger::merge(&mojmap, &inter)?;
    if let Some(p) = cached.parent() {
        fs::create_dir_all(p).map_err(|e| e.to_string())?;
    }
    fs::write(&cached, merged.to_tiny_v2()).map_err(|e| e.to_string())?;
    Ok(Some(merged))
}

/// Ensures an up-to-date `.flridx` exists for the project's target Minecraft + Fabric version,
/// indexing local or downloaded JARs and saving to both `~/.cache/flr/index/` and `<manifest_dir>/.flr/sdk.flridx`.
pub fn ensure_sdk_index(
    manifest_dir: &Path,
    manifest: &FabricManifest,
    force_resync: bool,
    server_override: Option<&Path>,
    prism_override: Option<&str>,
) -> Result<(PathBuf, SdkIndex, Option<TinyMappings>), String> {
    ensure_sdk_index_with_reporter(
        manifest_dir,
        manifest,
        force_resync,
        server_override,
        prism_override,
        &CliReporter,
    )
}

pub fn ensure_sdk_index_with_reporter(
    manifest_dir: &Path,
    manifest: &FabricManifest,
    force_resync: bool,
    server_override: Option<&Path>,
    prism_override: Option<&str>,
    reporter: &dyn ToolchainReporter,
) -> Result<(PathBuf, SdkIndex, Option<TinyMappings>), String> {
    let mc = &manifest.toolchain.mc_version;
    let global_idx_path = index_cache_path(mc);
    let local_idx_path = manifest_dir.join(".flr").join("sdk.flridx");

    let mappings = get_or_fetch_mappings_for_mc(mc).ok().flatten();

    if !force_resync
        && global_idx_path.is_file()
        && let Ok(idx) = SdkIndex::load_from_file(&global_idx_path)
    {
        let local_stale = !local_idx_path.is_file()
            || SdkIndex::load_from_file(&local_idx_path)
                .ok()
                .is_none_or(|local| {
                    local.mc_version != idx.mc_version
                        || local.fabric_api_version != idx.fabric_api_version
                        || local.classes.len() != idx.classes.len()
                });
        if !local_stale || idx.save_to_file(&local_idx_path).is_ok() {
            return Ok((local_idx_path, idx, mappings));
        }
        return Ok((global_idx_path, idx, mappings));
    }

    let discovered = discover_jars(manifest_dir, manifest, server_override, prism_override);
    let mc_jar = match discovered.mc_jar {
        Some(p) => p,
        None => {
            reporter.emit(ToolchainEvent::StageStarted {
                stage: "sync".into(),
                detail: format!("Downloading Minecraft {mc} JAR from Mojang Piston-Meta..."),
            });
            download_mc_jar_if_missing(mc)?
        }
    };
    let loader_jar = match discovered.fabric_loader_jar {
        Some(p) => p,
        None => {
            reporter.emit(ToolchainEvent::StageStarted {
                stage: "sync".into(),
                detail: format!(
                    "Downloading Fabric Loader {}...",
                    manifest.toolchain.fabric_loader.as_deref().unwrap_or("0.20.1")
                ),
            });
            download_fabric_loader_jar_if_missing(manifest.toolchain.fabric_loader.as_deref())?
        }
    };

    let mut jars: Vec<(SourceOrigin, &Path)> = vec![
        (SourceOrigin::Minecraft, mc_jar.as_path()),
        (SourceOrigin::FabricLoader, loader_jar.as_path()),
    ];
    if let Some(ref fapi) = discovered.fabric_api_jar {
        jars.push((SourceOrigin::FabricApi, fapi.as_path()));
    }
    for extra in &discovered.extra_jars {
        jars.push((SourceOrigin::Dependency, extra.as_path()));
    }

    reporter.emit(ToolchainEvent::StageStarted {
        stage: "sync".into(),
        detail: format!("Indexing {} JAR(s) for MC {mc}...", jars.len()),
    });
    let idx = build_sdk_index_from_jars(
        mc,
        manifest.toolchain.fabric_loader.as_deref().unwrap_or("0.20.1"),
        manifest.toolchain.fabric_api.as_deref().unwrap_or("*"),
        &jars,
        mappings.as_ref(),
    )?;

    idx.save_to_file(&global_idx_path)?;
    idx.save_to_file(&local_idx_path)?;
    reporter.emit(ToolchainEvent::StageStarted {
        stage: "sync".into(),
        detail: format!(
            "Indexed {} classes (obfuscated: {}) -> {}",
            idx.classes.len(),
            idx.is_obfuscated,
            local_idx_path.display()
        ),
    });

    Ok((local_idx_path, idx, mappings))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_releases_and_snapshots_from_piston_manifest() {
        let sample: Value = serde_json::json!({
            "versions": [
                {"id": "26.1-snapshot-1", "type": "snapshot", "url": "https://piston-meta.mojang.com/v1/26.1-snapshot-1.json"},
                {"id": "25w04a", "type": "snapshot", "url": "https://piston-meta.mojang.com/v1/25w04a.json"},
                {"id": "1.20.1", "type": "release", "url": "https://piston-meta.mojang.com/v1/1.20.1.json"}
            ]
        });
        assert_eq!(
            resolve_version_url_from_piston_json(&sample, "25w04a").unwrap(),
            "https://piston-meta.mojang.com/v1/25w04a.json"
        );
        assert_eq!(
            resolve_version_url_from_piston_json(&sample, "26.1-snapshot-1").unwrap(),
            "https://piston-meta.mojang.com/v1/26.1-snapshot-1.json"
        );
        assert_eq!(
            resolve_version_url_from_piston_json(&sample, "1.20.1").unwrap(),
            "https://piston-meta.mojang.com/v1/1.20.1.json"
        );
        assert!(resolve_version_url_from_piston_json(&sample, "99.9").is_err());
    }
}
