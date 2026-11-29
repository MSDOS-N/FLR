//! `cargo-fabric` — Universal Cargo build, SDK indexing, cross-compilation, and `.jar` packaging toolchain for FLR v2 mods.

use std::env;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use fabric_rs_codegen::emit_rust_binding;
use fabric_rs_core::manifest::{FabricManifest, SourceFallbackMode};
use zip::ZipArchive;

mod builder;
mod jar_packager;
mod source_bundler;
mod toolchain;
mod tree_shaker;

fn find_manifest_path(explicit: Option<PathBuf>) -> Result<PathBuf, String> {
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

fn print_help() {
    println!("cargo-fabric — Universal Rust <-> Fabric/Minecraft Build & Packaging Toolchain");
    println!();
    println!("USAGE:");
    println!("  cargo fabric <COMMAND> [OPTIONS]");
    println!();
    println!("COMMANDS:");
    println!("  sync       Index target Minecraft + Fabric API JARs & mappings into .flridx cache");
    println!("  build      Compile cdylib target(s), synthesize minimal .class handlers, package .jar");
    println!("  deploy     Copy built .jar into a Fabric server and/or Prism Launcher instance");
    println!("  new        Scaffold a standalone Rust Fabric mod project");
    println!("  inspect    Print handlers, natives, source fallback, and fabric.mod.json inside a .jar");
    println!("  bindings   Emit inspectable Rust bindings for a class from .flridx");
}

fn cmd_sync(args: &[String]) -> Result<(), String> {
    let mut manifest_opt = None;
    let mut server_opt = None;
    let mut prism_opt = None;
    let mut force = false;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--manifest-path" => {
                i += 1;
                manifest_opt = args.get(i).map(PathBuf::from);
            }
            "--server" => {
                i += 1;
                server_opt = args.get(i).map(PathBuf::from);
            }
            "--prism" => {
                i += 1;
                prism_opt = args.get(i).map(String::as_str);
            }
            "--force" => force = true,
            _ => {}
        }
        i += 1;
    }

    let manifest_path = find_manifest_path(manifest_opt)?;
    let manifest_dir = manifest_path.parent().unwrap_or(Path::new("."));
    let (_, manifest) = FabricManifest::from_cargo_toml(&manifest_path)?;
    toolchain::ensure_sdk_index(
        manifest_dir,
        &manifest,
        force,
        server_opt.as_deref(),
        prism_opt,
    )?;
    Ok(())
}

fn cmd_build(args: &[String]) -> Result<(), String> {
    let mut manifest_opt = None;
    let mut release = false;
    let mut fat_jar = false;
    let mut targets = Vec::new();
    let mut output_opt = None;
    let mut fallback_override = None;
    let mut strict_override = None;
    let mut server_opt = None;
    let mut prism_opt = None;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--manifest-path" => {
                i += 1;
                manifest_opt = args.get(i).map(PathBuf::from);
            }
            "--release" => release = true,
            "--fat-jar" => fat_jar = true,
            "--target" => {
                i += 1;
                if let Some(t) = args.get(i) {
                    targets.push(t.clone());
                }
            }
            "--output" | "--out" | "-o" => {
                i += 1;
                output_opt = args.get(i).map(PathBuf::from);
            }
            "--no-source-fallback" => fallback_override = Some(SourceFallbackMode::None),
            "--strict-targets" => strict_override = Some(true),
            "--server" => {
                i += 1;
                server_opt = args.get(i).map(PathBuf::from);
            }
            "--prism" => {
                i += 1;
                prism_opt = args.get(i).map(String::as_str);
            }
            _ => {}
        }
        i += 1;
    }

    let manifest_path = find_manifest_path(manifest_opt)?;
    let manifest_dir = manifest_path.parent().unwrap_or(Path::new("."));
    let (pkg_name, manifest) = FabricManifest::from_cargo_toml(&manifest_path)?;

    let (sdk_idx_path, sdk_index, mappings) = toolchain::ensure_sdk_index(
        manifest_dir,
        &manifest,
        false,
        server_opt.as_deref(),
        prism_opt,
    )?;

    let binaries = builder::compile_mod_targets(
        &manifest_path,
        &pkg_name,
        &manifest,
        &sdk_idx_path,
        release,
        &targets,
        fat_jar,
        strict_override,
    )?;

    let out_jar = output_opt.unwrap_or_else(|| jar_packager::default_output_jar_path(manifest_dir, &manifest));

    jar_packager::package_mod_jar(
        manifest_dir,
        &pkg_name,
        &manifest,
        &binaries,
        &sdk_index,
        &sdk_idx_path,
        mappings.as_ref(),
        &out_jar,
        fallback_override,
    )?;

    println!(">>> [success] Packaged Fabric mod JAR: {}", out_jar.display());
    Ok(())
}

fn cmd_deploy(args: &[String]) -> Result<(), String> {
    let mut jar_opt: Option<PathBuf> = None;
    let mut manifest_opt: Option<PathBuf> = None;
    let mut server_opt: Option<PathBuf> = None;
    let mut prism_opt: Option<String> = None;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--jar" => {
                i += 1;
                jar_opt = args.get(i).map(PathBuf::from);
            }
            "--manifest-path" => {
                i += 1;
                manifest_opt = args.get(i).map(PathBuf::from);
            }
            "--server" => {
                i += 1;
                server_opt = args.get(i).map(PathBuf::from);
            }
            "--prism" => {
                i += 1;
                prism_opt = args.get(i).map(String::clone);
            }
            _ => {}
        }
        i += 1;
    }

    let jar_path = match jar_opt {
        Some(p) => p,
        None => {
            let manifest_path = find_manifest_path(manifest_opt)?;
            let manifest_dir = manifest_path.parent().unwrap_or(Path::new("."));
            let (_, manifest) = FabricManifest::from_cargo_toml(&manifest_path)?;
            jar_packager::default_output_jar_path(manifest_dir, &manifest)
        }
    };

    if !jar_path.is_file() {
        return Err(format!("Built JAR not found at {}", jar_path.display()));
    }
    let file_name = jar_path
        .file_name()
        .ok_or("Invalid JAR filename")?;

    if let Some(srv) = server_opt {
        let mods_dir = srv.join("mods");
        fs::create_dir_all(&mods_dir).map_err(|e| e.to_string())?;
        let dest = mods_dir.join(file_name);
        fs::copy(&jar_path, &dest).map_err(|e| e.to_string())?;
        println!(">>> [deploy] Copied JAR to server: {}", dest.display());
    }

    if let Some(instance) = prism_opt {
        let home = env::var("HOME").map_err(|_| "HOME env var not set".to_string())?;
        let mods_dir = PathBuf::from(home)
            .join(".local/share/PrismLauncher/instances")
            .join(&instance)
            .join("minecraft/mods");
        if !mods_dir.is_dir() {
            return Err(format!("Prism instance mods dir not found: {}", mods_dir.display()));
        }
        let dest = mods_dir.join(file_name);
        fs::copy(&jar_path, &dest).map_err(|e| e.to_string())?;
        println!(">>> [deploy] Copied JAR to Prism '{instance}': {}", dest.display());
    }

    Ok(())
}

fn cmd_new(args: &[String]) -> Result<(), String> {
    let dir_str = args
        .first()
        .ok_or("Usage: cargo fabric new <dir> [--id <mod_id>] [--mc <version>] [--fabric-rs-path <path>]")?;
    let target_dir = PathBuf::from(dir_str);
    let default_id = target_dir
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("my_rust_mod")
        .replace('-', "_");

    let mut mod_id = default_id;
    let mut mc_ver = "26.3".to_string();
    let mut fabric_rs_dep = None;

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--id" => {
                i += 1;
                if let Some(v) = args.get(i) {
                    mod_id = v.clone();
                }
            }
            "--mc" => {
                i += 1;
                if let Some(v) = args.get(i) {
                    mc_ver = v.clone();
                }
            }
            "--fabric-rs-path" | "--sdk-path" => {
                i += 1;
                fabric_rs_dep = args.get(i).cloned();
            }
            _ => {}
        }
        i += 1;
    }

    let dep_line = if let Some(p) = fabric_rs_dep {
        format!("fabric-rs-sdk = {{ path = \"{p}\" }}")
    } else {
        "fabric-rs-sdk = \"0.2\"".to_string()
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
source_fallback = "self-contained"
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
    println!(">>> [new] Created standalone Rust Fabric mod at {}", target_dir.display());
    Ok(())
}

fn cmd_inspect(args: &[String]) -> Result<(), String> {
    let jar_path = args.first().ok_or("Usage: cargo fabric inspect <mod.jar>")?;
    let bytes = fs::read(jar_path).map_err(|e| e.to_string())?;
    let mut archive = ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|e| e.to_string())?;

    let mut classes = Vec::new();
    let mut natives = Vec::new();
    let mut has_src = false;
    let mut mod_json = String::new();

    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
        let name = entry.name().to_string();
        if name.ends_with(".class") && !name.starts_with("META-INF/flr-src/") {
            classes.push(name);
        } else if name.starts_with("META-INF/natives/") && !name.ends_with('/') {
            natives.push(name);
        } else if name.starts_with("META-INF/flr-src/") {
            has_src = true;
        } else if name == "fabric.mod.json" {
            let _ = entry.read_to_string(&mut mod_json);
        }
    }

    println!("=== JAR Inspection: {jar_path} ===");
    println!("Classes ({}):", classes.len());
    for c in &classes {
        println!("  - {c}");
    }
    println!("Natives ({}):", natives.len());
    for n in &natives {
        println!("  - {n}");
    }
    println!("Embedded Source Fallback: {has_src}");
    if !mod_json.is_empty() {
        println!("fabric.mod.json:\n{mod_json}");
    }
    Ok(())
}

fn cmd_bindings(args: &[String]) -> Result<(), String> {
    let mut class_name: Option<String> = None;
    let mut manifest_opt: Option<PathBuf> = None;
    let mut out_opt: Option<PathBuf> = None;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--class" => {
                i += 1;
                class_name = args.get(i).cloned();
            }
            "--manifest-path" => {
                i += 1;
                manifest_opt = args.get(i).map(PathBuf::from);
            }
            "--out" => {
                i += 1;
                out_opt = args.get(i).map(PathBuf::from);
            }
            _ => {}
        }
        i += 1;
    }

    let cls = class_name.ok_or("Usage: cargo fabric bindings --class <java.class.Name>")?;
    let manifest_path = find_manifest_path(manifest_opt)?;
    let manifest_dir = manifest_path.parent().unwrap_or(Path::new("."));
    let (_, manifest) = FabricManifest::from_cargo_toml(&manifest_path)?;
    let (_, idx, _) = toolchain::ensure_sdk_index(manifest_dir, &manifest, false, None, None)?;
    let entry = idx
        .find_class(&cls)
        .ok_or_else(|| format!("Class '{cls}' not found in SDK index"))?;
    let code = emit_rust_binding(entry, None, Some(&idx));
    if let Some(out) = out_opt {
        fs::write(&out, &code).map_err(|e| e.to_string())?;
        println!(">>> Wrote bindings to {}", out.display());
    } else {
        println!("{code}");
    }
    Ok(())
}

fn main() {
    let mut args: Vec<String> = env::args().collect();
    if args.len() > 1 && args[1] == "fabric" {
        args.remove(1);
    }

    let cmd = args.get(1).map(|s| s.as_str()).unwrap_or("help");
    let rest = if args.len() > 2 { &args[2..] } else { &[] };

    let res = match cmd {
        "sync" => cmd_sync(rest),
        "build" => cmd_build(rest),
        "deploy" => cmd_deploy(rest),
        "new" => cmd_new(rest),
        "inspect" => cmd_inspect(rest),
        "bindings" => cmd_bindings(rest),
        _ => {
            print_help();
            Ok(())
        }
    };

    if let Err(err) = res {
        eprintln!("Error: {err}");
        std::process::exit(1);
    }
}
