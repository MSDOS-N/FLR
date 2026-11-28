use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::Command;

use fabric_rs_core::manifest::{host_target_triple, triple_to_platform_parts, FabricManifest};

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct BuiltBinary {
    pub triple: String,
    pub platform: String,
    pub path: PathBuf,
}

fn tool_exists(bin: &str) -> bool {
    Command::new("which")
        .arg(bin)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

fn installed_rustup_targets() -> HashSet<String> {
    let mut set = HashSet::new();
    if let Ok(out) = Command::new("rustup")
        .args(["target", "list", "--installed"])
        .output()
    {
        if out.status.success() {
            for line in String::from_utf8_lossy(&out.stdout).lines() {
                let t = line.trim();
                if !t.is_empty() {
                    set.insert(t.to_string());
                }
            }
        }
    }
    set.insert(host_target_triple().to_string());
    set
}

fn select_builder_for_target(
    triple: &str,
    installed_targets: &HashSet<String>,
) -> Option<&'static str> {
    let host = host_target_triple();
    if triple == host {
        return Some("cargo");
    }
    if triple.contains("windows-msvc") && tool_exists("cargo-xwin") {
        return Some("cargo-xwin");
    }
    if tool_exists("cargo-zigbuild") && tool_exists("zig") {
        return Some("cargo-zigbuild");
    }
    if tool_exists("cross") {
        return Some("cross");
    }
    if installed_targets.contains(triple) {
        if triple == "x86_64-pc-windows-gnu" && tool_exists("x86_64-w64-mingw32-gcc") {
            return Some("cargo");
        }
        if triple == "aarch64-unknown-linux-gnu" && tool_exists("aarch64-linux-gnu-gcc") {
            return Some("cargo");
        }
    }
    None
}

fn find_cdylib_in_dir(dir: &Path, expected_stem: &str) -> Option<PathBuf> {
    if !dir.is_dir() {
        return None;
    }
    let entries: Vec<_> = std::fs::read_dir(dir).ok()?.flatten().collect();
    for entry in &entries {
        let path = entry.path();
        let ext = path.extension().and_then(|s| s.to_str()).unwrap_or("");
        if ext == "so" || ext == "dll" || ext == "dylib" {
            let stem = path.file_stem()?.to_string_lossy();
            let clean = stem.strip_prefix("lib").unwrap_or(&stem);
            if clean == expected_stem {
                return Some(path);
            }
        }
    }
    None
}

/// Compiles the mod crate across the requested targets, automatically selecting available
/// cross-toolchains (`cargo`, `cargo-zigbuild`, `cross`, `cargo-xwin`) and gracefully skipping
/// unavailable foreign targets unless `strict_targets` is set.
pub fn compile_mod_targets(
    manifest_path: &Path,
    pkg_name: &str,
    manifest: &FabricManifest,
    sdk_index_path: &Path,
    release: bool,
    cli_targets: &[String],
    fat_jar: bool,
    strict_override: Option<bool>,
) -> Result<Vec<BuiltBinary>, String> {
    let host = host_target_triple().to_string();
    let targets: Vec<String> = if !cli_targets.is_empty() {
        cli_targets.to_vec()
    } else if fat_jar {
        let mut list = manifest.build.targets.clone();
        if !list.contains(&host) {
            list.insert(0, host.clone());
        }
        list
    } else {
        vec![host.clone()]
    };

    let strict = strict_override.unwrap_or(manifest.build.strict_targets);
    let installed = installed_rustup_targets();

    let mut meta_cmd = cargo_metadata::MetadataCommand::new();
    meta_cmd.manifest_path(manifest_path);
    let meta = meta_cmd
        .exec()
        .map_err(|e| format!("Failed to read cargo_metadata: {e}"))?;
    let target_dir = std::env::var("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| meta.target_directory.as_std_path().to_path_buf());

    let profile = if release { "release" } else { "debug" };
    let expected_stem = pkg_name.replace('-', "_");
    let mut built = Vec::new();

    for triple in &targets {
        let Some(tool) = select_builder_for_target(triple, &installed) else {
            let msg = format!(
                "Cross-toolchain for '{triple}' not installed (install cargo-zigbuild+zig, cross, or mingw linker); relying on source fallback if enabled."
            );
            if strict || triple == &host {
                return Err(msg);
            }
            println!(">>> [build] Skipping {triple}: {msg}");
            continue;
        };

        println!(">>> [build] Compiling {pkg_name} for {triple} using {tool}...");
        let mut cmd = Command::new(tool);
        if tool == "cargo-zigbuild" {
            cmd.arg("zigbuild");
        } else if tool == "cargo-xwin" {
            cmd.arg("xwin");
            cmd.arg("build");
        } else {
            cmd.arg("build");
        }
        cmd.arg("--manifest-path").arg(manifest_path);
        if release {
            cmd.arg("--release");
        }
        if triple != &host || tool != "cargo" {
            cmd.arg("--target").arg(triple);
        }
        cmd.env("FLR_SDK_INDEX", sdk_index_path);

        let status = cmd
            .status()
            .map_err(|e| format!("Failed to run {tool} for {triple}: {e}"))?;
        if !status.success() {
            let err_msg = format!("Compilation failed for target {triple}");
            if strict || triple == &host {
                return Err(err_msg);
            }
            eprintln!(">>> [warn] {err_msg}; continuing.");
            continue;
        }

        let out_dir = if triple == &host && tool == "cargo" {
            target_dir.join(profile)
        } else {
            target_dir.join(triple).join(profile)
        };
        let lib_path = find_cdylib_in_dir(&out_dir, &expected_stem).ok_or_else(|| {
            format!(
                "Compiled cdylib for '{expected_stem}' not found in {}",
                out_dir.display()
            )
        })?;

        let (platform, _, _) = triple_to_platform_parts(triple);
        built.push(BuiltBinary {
            triple: triple.clone(),
            platform: platform.to_string(),
            path: lib_path,
        });
    }

    if built.is_empty() {
        return Err("No native targets succeeded in compiling".to_string());
    }

    Ok(built)
}
