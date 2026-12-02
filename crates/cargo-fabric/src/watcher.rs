//! Development file-watcher loop for `cargo fabric watch`.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use fabric_rs_core::manifest::{FabricManifest, SourceFallbackMode};
use walkdir::WalkDir;

use crate::{builder, jar_packager, toolchain, CliReporter, ToolchainEvent, ToolchainReporter};

type Fingerprint = BTreeMap<PathBuf, (u64, Option<SystemTime>)>;

fn collect_watch_fingerprint(manifest_dir: &Path) -> Fingerprint {
    let mut map = Fingerprint::new();
    let cargo_toml = manifest_dir.join("Cargo.toml");
    if let Ok(meta) = fs::metadata(&cargo_toml) {
        map.insert(cargo_toml, (meta.len(), meta.modified().ok()));
    }
    for sub in ["src", "assets", "data"] {
        let dir = manifest_dir.join(sub);
        if !dir.is_dir() {
            continue;
        }
        for entry in WalkDir::new(dir).into_iter().flatten() {
            let p = entry.path();
            if p.is_file()
                && let Ok(meta) = fs::metadata(p)
            {
                map.insert(p.to_path_buf(), (meta.len(), meta.modified().ok()));
            }
        }
    }
    map
}

pub fn deploy_hot_reload_artifacts(
    server_dir: &Path,
    manifest: &FabricManifest,
    cdylib_path: &Path,
    reporter: &dyn ToolchainReporter,
) -> Result<(PathBuf, PathBuf), String> {
    let hot_dir = server_dir
        .join("config")
        .join(manifest.clean_id())
        .join("hot_reload");
    fs::create_dir_all(&hot_dir).map_err(|e| e.to_string())?;
    let file_name = cdylib_path
        .file_name()
        .ok_or_else(|| "Invalid cdylib filename".to_string())?;
    let dest_lib = hot_dir.join(file_name);
    fs::copy(cdylib_path, &dest_lib)
        .map_err(|e| format!("Failed to stage hot-reload lib {}: {e}", dest_lib.display()))?;
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let trigger = hot_dir.join("reload.trigger");
    fs::write(&trigger, format!("{stamp}\n")).map_err(|e| e.to_string())?;
    reporter.emit(ToolchainEvent::HotReloadStaged {
        lib_path: dest_lib.clone(),
        trigger_path: trigger.clone(),
    });
    Ok((dest_lib, trigger))
}

pub fn run_watch(
    manifest_path: &Path,
    release: bool,
    server_opt: Option<&Path>,
    prism_opt: Option<&str>,
    hot_reload: bool,
    once: bool,
) -> Result<(), String> {
    run_watch_with_reporter(
        manifest_path,
        release,
        server_opt,
        prism_opt,
        hot_reload,
        once,
        &CliReporter,
        None,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn run_watch_with_reporter(
    manifest_path: &Path,
    release: bool,
    server_opt: Option<&Path>,
    prism_opt: Option<&str>,
    hot_reload: bool,
    once: bool,
    reporter: &dyn ToolchainReporter,
    cancel_flag: Option<&AtomicBool>,
) -> Result<(), String> {
    let manifest_dir = manifest_path.parent().unwrap_or(Path::new("."));
    let (pkg_name, manifest) = FabricManifest::from_cargo_toml(manifest_path)?;

    let (sdk_idx_path, sdk_index, mappings) = toolchain::ensure_sdk_index_with_reporter(
        manifest_dir,
        &manifest,
        false,
        server_opt,
        prism_opt,
        reporter,
    )?;

    let mut last_fp = collect_watch_fingerprint(manifest_dir);
    loop {
        if cancel_flag.is_some_and(|f| f.load(Ordering::Relaxed)) {
            return Ok(());
        }
        match builder::compile_mod_targets_with_reporter(
            manifest_path,
            &pkg_name,
            &manifest,
            &sdk_idx_path,
            release,
            &[],
            false,
            None,
            reporter,
            cancel_flag,
        ) {
            Ok(binaries) => {
                let out_jar = jar_packager::default_output_jar_path(manifest_dir, &manifest);
                if let Err(err) = jar_packager::package_mod_jar_with_reporter(
                    manifest_dir,
                    &pkg_name,
                    &manifest,
                    &binaries,
                    &sdk_index,
                    &sdk_idx_path,
                    mappings.as_ref(),
                    &out_jar,
                    Some(SourceFallbackMode::None),
                    reporter,
                ) {
                    reporter.emit(ToolchainEvent::Warning(format!(
                        "[watch] JAR packaging failed: {err}"
                    )));
                } else {
                    reporter.emit(ToolchainEvent::JarPackaged {
                        output_jar: out_jar.clone(),
                    });
                    if let Some(srv) = server_opt {
                        let mods_dir = srv.join("mods");
                        let _ = fs::create_dir_all(&mods_dir);
                        if let Some(name) = out_jar.file_name() {
                            let dest = mods_dir.join(name);
                            match fs::copy(&out_jar, &dest) {
                                Ok(_) => reporter.emit(ToolchainEvent::StageStarted {
                                    stage: "watch".into(),
                                    detail: format!("Deployed -> {}", dest.display()),
                                }),
                                Err(e) => reporter.emit(ToolchainEvent::Warning(format!(
                                    "[watch] Deploy error: {e}"
                                ))),
                            }
                        }
                        if hot_reload
                            && let Some(primary) = binaries.first()
                            && let Err(e) =
                                deploy_hot_reload_artifacts(srv, &manifest, &primary.path, reporter)
                        {
                            reporter.emit(ToolchainEvent::Warning(format!(
                                "[watch] Hot-reload stage error: {e}"
                            )));
                        }
                    }
                }
            }
            Err(err) => {
                reporter.emit(ToolchainEvent::Warning(format!("[watch] Build error: {err}")));
                if once {
                    return Err(err);
                }
            }
        }

        if once {
            return Ok(());
        }

        reporter.emit(ToolchainEvent::StageStarted {
            stage: "watch".into(),
            detail: "Watching src/, assets/, data/, Cargo.toml for changes...".into(),
        });
        loop {
            if cancel_flag.is_some_and(|f| f.load(Ordering::Relaxed)) {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(400));
            let next_fp = collect_watch_fingerprint(manifest_dir);
            if next_fp != last_fp {
                last_fp = next_fp;
                reporter.emit(ToolchainEvent::StageStarted {
                    stage: "watch".into(),
                    detail: "Change detected; rebuilding...".into(),
                });
                break;
            }
        }
    }
}
