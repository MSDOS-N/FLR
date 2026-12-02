//! `cargo_fabric` — Library & CLI toolchain API for FLR v2 Rust Minecraft Fabric mods.

use std::env;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::Sender;

use fabric_rs_codegen::emit_rust_binding;
use fabric_rs_core::manifest::{FabricManifest, SourceFallbackMode};
use serde::{Deserialize, Serialize};
use zip::ZipArchive;

pub mod builder;
pub mod jar_packager;
pub mod source_bundler;
pub mod toolchain;
pub mod tree_shaker;
pub mod watcher;

/// Structured progress/diagnostic events emitted by `cargo_fabric` operations for IDE & CLI consumers.
#[derive(Debug, Clone)]
pub enum ToolchainEvent {
    StageStarted { stage: String, detail: String },
    LogLine { is_stderr: bool, line: String },
    TargetCompiled { triple: String, binary_path: PathBuf },
    Warning(String),
    JarPackaged { output_jar: PathBuf },
    HotReloadStaged { lib_path: PathBuf, trigger_path: PathBuf },
    Finished { success: bool, summary: String },
}

/// Sink for structured toolchain progress and compiler output.
pub trait ToolchainReporter: Send + Sync {
    fn emit(&self, event: ToolchainEvent);
}

/// Default CLI reporter writing events to stdout/stderr.
#[derive(Debug, Default)]
pub struct CliReporter;

impl ToolchainReporter for CliReporter {
    fn emit(&self, event: ToolchainEvent) {
        match event {
            ToolchainEvent::StageStarted { stage, detail } => {
                println!(">>> [{stage}] {detail}");
            }
            ToolchainEvent::LogLine { is_stderr: false, line } => println!("{line}"),
            ToolchainEvent::LogLine { is_stderr: true, line } => eprintln!("{line}"),
            ToolchainEvent::TargetCompiled { triple, binary_path } => {
                println!(">>> [build] Compiled {triple} -> {}", binary_path.display());
            }
            ToolchainEvent::Warning(msg) => eprintln!(">>> [WARNING] {msg}"),
            ToolchainEvent::JarPackaged { output_jar } => {
                println!(">>> [success] Packaged Fabric mod JAR: {}", output_jar.display());
            }
            ToolchainEvent::HotReloadStaged { lib_path, trigger_path } => {
                println!(
                    ">>> [hot-reload] Staged {} & touched {}",
                    lib_path.display(),
                    trigger_path.display()
                );
            }
            ToolchainEvent::Finished { .. } => {}
        }
    }
}

/// Silent reporter for programmatic checks and tests.
#[derive(Debug, Default)]
pub struct NullReporter;

impl ToolchainReporter for NullReporter {
    fn emit(&self, _event: ToolchainEvent) {}
}

/// Channel-backed reporter forwarding [`ToolchainEvent`] messages to an IDE UI thread.
#[derive(Debug, Clone)]
pub struct ChannelReporter {
    tx: Sender<ToolchainEvent>,
}

impl ChannelReporter {
    pub fn new(tx: Sender<ToolchainEvent>) -> Self {
        Self { tx }
    }
}

impl ToolchainReporter for ChannelReporter {
    fn emit(&self, event: ToolchainEvent) {
        let _ = self.tx.send(event);
    }
}

#[derive(Debug, Clone, Default)]
pub struct SyncOptions {
    pub manifest_path: Option<PathBuf>,
    pub server_dir: Option<PathBuf>,
    pub prism_instance: Option<String>,
    pub force: bool,
}

#[derive(Debug, Clone, Default)]
pub struct BuildOptions {
    pub manifest_path: Option<PathBuf>,
    pub release: bool,
    pub fat_jar: bool,
    pub targets: Vec<String>,
    pub output_jar: Option<PathBuf>,
    pub source_fallback_override: Option<SourceFallbackMode>,
    pub strict_targets_override: Option<bool>,
    pub server_dir: Option<PathBuf>,
    pub prism_instance: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct DeployOptions {
    pub jar_path: Option<PathBuf>,
    pub manifest_path: Option<PathBuf>,
    pub server_dir: Option<PathBuf>,
    pub prism_instance: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct WatchOptions {
    pub manifest_path: Option<PathBuf>,
    pub server_dir: Option<PathBuf>,
    pub prism_instance: Option<String>,
    pub release: bool,
    pub hot_reload: bool,
    pub once: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InspectReport {
    pub jar_path: PathBuf,
    pub classes: Vec<String>,
    pub natives: Vec<String>,
    pub has_source_fallback: bool,
    pub has_mappings_bin: bool,
    pub fabric_mod_json: Option<String>,
    pub mixin_configs: Vec<String>,
}

/// Locates `Cargo.toml` starting from the given explicit path or walking up from the current directory.
pub fn find_manifest_path(explicit: Option<PathBuf>) -> Result<PathBuf, String> {
    if let Some(p) = explicit {
        return Ok(p);
    }
    let cwd = env::current_dir().map_err(|e| e.to_string())?;
    let mut dir = cwd.as_path();
    loop {
        let candidate = dir.join("Cargo.toml");
        if candidate.is_file() {
            return Ok(candidate);
        }
        match dir.parent() {
            Some(parent) => dir = parent,
            None => break,
        }
    }
    Err("Could not locate Cargo.toml in current directory or any parent".to_string())
}

/// Runs SDK JAR discovery/indexing (`.flr/sdk.flridx`).
pub fn sync_project(opts: &SyncOptions, reporter: &dyn ToolchainReporter) -> Result<PathBuf, String> {
    let manifest_path = find_manifest_path(opts.manifest_path.clone())?;
    let manifest_dir = manifest_path.parent().unwrap_or(Path::new("."));
    let (_, manifest) = FabricManifest::from_cargo_toml(&manifest_path)?;
    let (idx_path, _, _) = toolchain::ensure_sdk_index_with_reporter(
        manifest_dir,
        &manifest,
        opts.force,
        opts.server_dir.as_deref(),
        opts.prism_instance.as_deref(),
        reporter,
    )?;
    reporter.emit(ToolchainEvent::Finished {
        success: true,
        summary: format!("SDK synced to {}", idx_path.display()),
    });
    Ok(idx_path)
}

/// Compiles mod targets and packages the output Fabric `.jar`.
pub fn build_project(
    opts: &BuildOptions,
    reporter: &dyn ToolchainReporter,
    cancel_flag: Option<&AtomicBool>,
) -> Result<PathBuf, String> {
    let manifest_path = find_manifest_path(opts.manifest_path.clone())?;
    let manifest_dir = manifest_path.parent().unwrap_or(Path::new("."));
    let (pkg_name, manifest) = FabricManifest::from_cargo_toml(&manifest_path)?;

    let (sdk_idx_path, sdk_index, mappings) = toolchain::ensure_sdk_index_with_reporter(
        manifest_dir,
        &manifest,
        false,
        opts.server_dir.as_deref(),
        opts.prism_instance.as_deref(),
        reporter,
    )?;

    let binaries = builder::compile_mod_targets_with_reporter(
        &manifest_path,
        &pkg_name,
        &manifest,
        &sdk_idx_path,
        opts.release,
        &opts.targets,
        opts.fat_jar,
        opts.strict_targets_override,
        reporter,
        cancel_flag,
    )?;

    let out_jar = opts
        .output_jar
        .clone()
        .unwrap_or_else(|| jar_packager::default_output_jar_path(manifest_dir, &manifest));

    jar_packager::package_mod_jar_with_reporter(
        manifest_dir,
        &pkg_name,
        &manifest,
        &binaries,
        &sdk_index,
        &sdk_idx_path,
        mappings.as_ref(),
        &out_jar,
        opts.source_fallback_override,
        reporter,
    )?;

    reporter.emit(ToolchainEvent::JarPackaged {
        output_jar: out_jar.clone(),
    });
    reporter.emit(ToolchainEvent::Finished {
        success: true,
        summary: format!("Packaged {}", out_jar.display()),
    });
    Ok(out_jar)
}

/// Deploys a built `.jar` to a Fabric server `mods/` folder and/or Prism Launcher instance.
pub fn deploy_project(opts: &DeployOptions, reporter: &dyn ToolchainReporter) -> Result<Vec<PathBuf>, String> {
    let jar_path = match &opts.jar_path {
        Some(p) => p.clone(),
        None => {
            let manifest_path = find_manifest_path(opts.manifest_path.clone())?;
            let manifest_dir = manifest_path.parent().unwrap_or(Path::new("."));
            let (_, manifest) = FabricManifest::from_cargo_toml(&manifest_path)?;
            jar_packager::default_output_jar_path(manifest_dir, &manifest)
        }
    };

    if !jar_path.is_file() {
        return Err(format!("Built JAR not found at {}", jar_path.display()));
    }
    let file_name = jar_path.file_name().ok_or("Invalid JAR filename")?;
    let mut deployed = Vec::new();

    if let Some(srv) = &opts.server_dir {
        let mods_dir = srv.join("mods");
        fs::create_dir_all(&mods_dir).map_err(|e| e.to_string())?;
        let dest = mods_dir.join(file_name);
        fs::copy(&jar_path, &dest).map_err(|e| e.to_string())?;
        reporter.emit(ToolchainEvent::StageStarted {
            stage: "deploy".into(),
            detail: format!("Copied JAR to server: {}", dest.display()),
        });
        deployed.push(dest);
    }

    if let Some(instance) = &opts.prism_instance {
        let mods_dir = prism_instance_mods_dir(instance)?;
        if !mods_dir.is_dir() {
            return Err(format!("Prism instance mods dir not found: {}", mods_dir.display()));
        }
        let dest = mods_dir.join(file_name);
        fs::copy(&jar_path, &dest).map_err(|e| e.to_string())?;
        reporter.emit(ToolchainEvent::StageStarted {
            stage: "deploy".into(),
            detail: format!("Copied JAR to Prism '{instance}': {}", dest.display()),
        });
        deployed.push(dest);
    }

    Ok(deployed)
}

/// Cross-platform Prism Launcher `minecraft/mods` directory resolver.
pub fn prism_instance_mods_dir(instance: &str) -> Result<PathBuf, String> {
    let base = prism_launcher_base_dir()
        .ok_or_else(|| "Could not determine Prism Launcher directory on this OS".to_string())?;
    Ok(base.join("instances").join(instance).join("minecraft").join("mods"))
}

/// Cross-platform Prism Launcher base directory resolver.
pub fn prism_launcher_base_dir() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        env::var("APPDATA")
            .ok()
            .map(|p| PathBuf::from(p).join("PrismLauncher"))
    }
    #[cfg(target_os = "macos")]
    {
        env::var("HOME")
            .ok()
            .map(|h| PathBuf::from(h).join("Library/Application Support/PrismLauncher"))
    }
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        env::var("XDG_DATA_HOME")
            .ok()
            .map(|x| PathBuf::from(x).join("PrismLauncher"))
            .or_else(|| {
                env::var("HOME")
                    .ok()
                    .map(|h| PathBuf::from(h).join(".local/share/PrismLauncher"))
            })
    }
}

/// Scaffolds a standalone Rust Fabric mod project.
pub fn create_new_mod(
    target_dir: &Path,
    mod_id: &str,
    mc_ver: &str,
    fabric_rs_dep: Option<&str>,
    reporter: &dyn ToolchainReporter,
) -> Result<(), String> {
    let dep_line = if let Some(p) = fabric_rs_dep {
        format!("fabric-rs-sdk = {{ path = \"{p}\" }}")
    } else {
        "fabric-rs-sdk = \"0.3\"".to_string()
    };

    fs::create_dir_all(target_dir.join("src")).map_err(|e| e.to_string())?;
    let cargo_toml = format!(
        r#"[package]
name = "{pkg_name}"
version = "0.1.0"
edition = "2024"

[workspace]

[lib]
crate-type = ["cdylib"]

[dependencies]
{dep_line}

[package.metadata.fabric]
id = "{mod_id}"
name = "{mod_id}"
environment = "*"

[package.metadata.fabric.toolchain]
mc_version = "{mc_ver}"

[package.metadata.fabric.build]
# Use `cargo fabric build --fat-jar` to bundle cross-compiled natives without Rust source fallback.
# Switch to "thin" or "self-contained" only if distributing source-fallback JARs intentionally.
source_fallback = "none"
"#,
        pkg_name = mod_id.replace('_', "-")
    );

    let lib_rs = format!(
        r#"use fabric_rs::prelude::*;

#[mod_init]
pub fn on_init(ctx: &mut JvmContext<'_>) -> Result<(), FabricError> {{
    println!("[{mod_id}] Initialized on MC {{}}!", ctx.mc_version());
    ServerLifecycleEvents::on_server_started(ctx, |_ctx, server| {{
        println!("[{mod_id}] Server started!");
        let _ = server;
        Ok(())
    }})?;
    Ok(())
}}
"#
    );

    fs::write(target_dir.join("Cargo.toml"), cargo_toml).map_err(|e| e.to_string())?;
    fs::write(target_dir.join("src/lib.rs"), lib_rs).map_err(|e| e.to_string())?;
    reporter.emit(ToolchainEvent::StageStarted {
        stage: "new".into(),
        detail: format!("Created standalone Rust Fabric mod at {}", target_dir.display()),
    });
    Ok(())
}

/// Inspects a built FLR `.jar` file and returns structured metadata for CLI and IDE inspection.
pub fn inspect_jar(jar_path: &Path) -> Result<InspectReport, String> {
    let bytes = fs::read(jar_path).map_err(|e| e.to_string())?;
    let mut archive = ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|e| e.to_string())?;

    let mut classes = Vec::new();
    let mut natives = Vec::new();
    let mut has_source_fallback = false;
    let mut has_mappings_bin = false;
    let mut fabric_mod_json = None;
    let mut mixin_configs = Vec::new();

    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
        let name = entry.name().to_string();
        if name.ends_with(".class") && !name.starts_with("META-INF/flr-src/") {
            classes.push(name);
        } else if name.starts_with("META-INF/natives/") && !name.ends_with('/') {
            natives.push(name);
        } else if name.starts_with("META-INF/flr-src/") {
            has_source_fallback = true;
        } else if name == "fabric_rs_mappings.bin" {
            has_mappings_bin = true;
        } else if name == "fabric.mod.json" {
            let mut s = String::new();
            let _ = entry.read_to_string(&mut s);
            fabric_mod_json = Some(s);
        } else if name.ends_with(".mixins.json") {
            mixin_configs.push(name);
        }
    }

    Ok(InspectReport {
        jar_path: jar_path.to_path_buf(),
        classes,
        natives,
        has_source_fallback,
        has_mappings_bin,
        fabric_mod_json,
        mixin_configs,
    })
}

/// Emits Rust binding code for a class from the project's `.flridx`.
pub fn generate_bindings(
    class_name: &str,
    manifest_opt: Option<PathBuf>,
    reporter: &dyn ToolchainReporter,
) -> Result<String, String> {
    let manifest_path = find_manifest_path(manifest_opt)?;
    let manifest_dir = manifest_path.parent().unwrap_or(Path::new("."));
    let (_, manifest) = FabricManifest::from_cargo_toml(&manifest_path)?;
    let (_, idx, _) =
        toolchain::ensure_sdk_index_with_reporter(manifest_dir, &manifest, false, None, None, reporter)?;
    let entry = idx
        .find_class(class_name)
        .ok_or_else(|| format!("Class '{class_name}' not found in SDK index"))?;
    Ok(emit_rust_binding(entry, None, Some(&idx)))
}

/// Runs the watch loop with structured reporting and cancellation support.
pub fn watch_project(
    opts: &WatchOptions,
    reporter: &dyn ToolchainReporter,
    cancel_flag: Option<&AtomicBool>,
) -> Result<(), String> {
    let manifest_path = find_manifest_path(opts.manifest_path.clone())?;
    watcher::run_watch_with_reporter(
        &manifest_path,
        opts.release,
        opts.server_dir.as_deref(),
        opts.prism_instance.as_deref(),
        opts.hot_reload,
        opts.once,
        reporter,
        cancel_flag,
    )
}
