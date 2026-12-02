use std::collections::HashSet;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};

use fabric_rs_core::manifest::{host_target_triple, triple_to_platform_parts, FabricManifest};

use crate::{CliReporter, ToolchainEvent, ToolchainReporter};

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
        && out.status.success() {
            for line in String::from_utf8_lossy(&out.stdout).lines() {
                let t = line.trim();
                if !t.is_empty() {
                    set.insert(t.to_string());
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
        if triple == "riscv64gc-unknown-linux-gnu" && tool_exists("riscv64-linux-gnu-gcc") {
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

fn compute_msvc_rustflags(triple: &str, existing_target: Option<&str>, existing_global: Option<&str>) -> (String, String) {
    let env_key = format!(
        "CARGO_TARGET_{}_RUSTFLAGS",
        triple.to_ascii_uppercase().replace('-', "_")
    );
    let existing = existing_target.or(existing_global).unwrap_or("");
    let updated = if existing.contains("+crt-static") {
        existing.to_string()
    } else if existing.trim().is_empty() {
        "-C target-feature=+crt-static".to_string()
    } else {
        format!("{existing} -C target-feature=+crt-static")
    };
    (env_key, updated)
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
    compile_mod_targets_with_reporter(
        manifest_path,
        pkg_name,
        manifest,
        sdk_index_path,
        release,
        cli_targets,
        fat_jar,
        strict_override,
        &CliReporter,
        None,
    )
}

/// Compiles the mod crate with structured progress reporting and optional cancellation.
#[allow(clippy::too_many_arguments)]
pub fn compile_mod_targets_with_reporter(
    manifest_path: &Path,
    pkg_name: &str,
    manifest: &FabricManifest,
    sdk_index_path: &Path,
    release: bool,
    cli_targets: &[String],
    fat_jar: bool,
    strict_override: Option<bool>,
    reporter: &dyn ToolchainReporter,
    cancel_flag: Option<&AtomicBool>,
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
    let mut skipped: Vec<(String, String)> = Vec::new();

    for triple in &targets {
        if cancel_flag.is_some_and(|f| f.load(Ordering::Relaxed)) {
            return Err("Build cancelled by user".to_string());
        }
        let Some(tool) = select_builder_for_target(triple, &installed) else {
            let msg = format!(
                "Cross-toolchain for '{triple}' not installed (install cargo-zigbuild+zig, cross, or mingw/gcc cross-linker)"
            );
            if strict || triple == &host {
                return Err(msg);
            }
            reporter.emit(ToolchainEvent::StageStarted {
                stage: "build".into(),
                detail: format!("Skipping {triple}: {msg}"),
            });
            skipped.push((triple.clone(), msg));
            continue;
        };

        reporter.emit(ToolchainEvent::StageStarted {
            stage: "build".into(),
            detail: format!("Compiling {pkg_name} for {triple} using {tool}..."),
        });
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
        cmd.env("FLR_STRICT_VALIDATE", "1");

        // Ensure Windows MSVC builds statically link the MSVC CRT (`+crt-static`)
        // so players do not hit missing VCRUNTIME140.dll errors on clean Windows systems.
        if tool == "cargo-xwin" || triple.contains("windows-msvc") {
            let existing_target = std::env::var(format!(
                "CARGO_TARGET_{}_RUSTFLAGS",
                triple.to_ascii_uppercase().replace('-', "_")
            ))
            .ok();
            let existing_global = std::env::var("RUSTFLAGS").ok();
            let (env_key, updated) = compute_msvc_rustflags(
                triple,
                existing_target.as_deref(),
                existing_global.as_deref(),
            );
            cmd.env(env_key, updated);
        }

        cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut child = cmd
            .spawn()
            .map_err(|e| format!("Failed to run {tool} for {triple}: {e}"))?;

        let stdout_handle = child.stdout.take();
        let stderr_handle = child.stderr.take();
        let status = std::thread::scope(|s| {
            let t_out = stdout_handle.map(|out| {
                s.spawn(move || {
                    for line in BufReader::new(out).lines().map_while(Result::ok) {
                        reporter.emit(ToolchainEvent::LogLine {
                            is_stderr: false,
                            line,
                        });
                    }
                })
            });
            let t_err = stderr_handle.map(|err| {
                s.spawn(move || {
                    for line in BufReader::new(err).lines().map_while(Result::ok) {
                        reporter.emit(ToolchainEvent::LogLine {
                            is_stderr: true,
                            line,
                        });
                    }
                })
            });

            loop {
                if cancel_flag.is_some_and(|f| f.load(Ordering::Relaxed)) {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err("Build cancelled by user".to_string());
                }
                match child.try_wait() {
                    Ok(Some(st)) => {
                        if let Some(h) = t_out {
                            let _ = h.join();
                        }
                        if let Some(h) = t_err {
                            let _ = h.join();
                        }
                        return Ok(st);
                    }
                    Ok(None) => std::thread::sleep(std::time::Duration::from_millis(40)),
                    Err(e) => return Err(format!("Failed waiting on {tool}: {e}")),
                }
            }
        })?;
        if !status.success() {
            let err_msg = format!("Compilation failed for target {triple}");
            if strict || triple == &host {
                return Err(err_msg);
            }
            reporter.emit(ToolchainEvent::Warning(format!("{err_msg}; continuing.")));
            skipped.push((triple.clone(), err_msg));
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
        reporter.emit(ToolchainEvent::TargetCompiled {
            triple: triple.clone(),
            binary_path: lib_path.clone(),
        });
        built.push(BuiltBinary {
            triple: triple.clone(),
            platform: platform.to_string(),
            path: lib_path,
        });
    }

    if built.is_empty() {
        return Err("No native targets succeeded in compiling".to_string());
    }

    if fat_jar && !skipped.is_empty() {
        let details = skipped
            .iter()
            .map(|(t, r)| format!("  - {t}: {r}"))
            .collect::<Vec<_>>()
            .join("\n");
        reporter.emit(ToolchainEvent::Warning(format!(
            "--fat-jar skipped {} target(s) without an available toolchain or clean build:\n{details}\nRe-run with `--strict-targets` to fail CI builds on any missing platform binary.",
            skipped.len()
        )));
    }

    Ok(built)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn injects_crt_static_without_clobbering_existing_rustflags() {
        let (k1, v1) = compute_msvc_rustflags("x86_64-pc-windows-msvc", None, None);
        assert_eq!(k1, "CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS");
        assert_eq!(v1, "-C target-feature=+crt-static");

        let (k2, v2) = compute_msvc_rustflags(
            "aarch64-pc-windows-msvc",
            Some("-C opt-level=3"),
            Some("-C debuginfo=0"),
        );
        assert_eq!(k2, "CARGO_TARGET_AARCH64_PC_WINDOWS_MSVC_RUSTFLAGS");
        assert_eq!(v2, "-C opt-level=3 -C target-feature=+crt-static");

        let (_k3, v3) = compute_msvc_rustflags(
            "x86_64-pc-windows-msvc",
            Some("-C target-feature=+crt-static -C lto"),
            None,
        );
        assert_eq!(v3, "-C target-feature=+crt-static -C lto");
    }
}
