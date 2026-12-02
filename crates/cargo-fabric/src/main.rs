//! `cargo-fabric` — CLI entrypoint delegating to the `cargo_fabric` library API.

use std::env;
use std::fs;
use std::path::PathBuf;

use cargo_fabric::{
    build_project, create_new_mod, deploy_project, generate_bindings, inspect_jar, sync_project,
    watch_project, BuildOptions, CliReporter, DeployOptions, SyncOptions, WatchOptions,
};
use fabric_rs_core::manifest::SourceFallbackMode;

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
    println!("  watch      Watch src/, assets/, data/, Cargo.toml and rebuild/stage automatically");
    println!("  new        Scaffold a standalone Rust Fabric mod project");
    println!("  inspect    Print handlers, natives, source fallback, and fabric.mod.json inside a .jar");
    println!("  bindings   Emit inspectable Rust bindings for a class from .flridx");
}

fn cmd_sync(args: &[String]) -> Result<(), String> {
    let mut opts = SyncOptions::default();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--manifest-path" => {
                i += 1;
                opts.manifest_path = args.get(i).map(PathBuf::from);
            }
            "--server" => {
                i += 1;
                opts.server_dir = args.get(i).map(PathBuf::from);
            }
            "--prism" => {
                i += 1;
                opts.prism_instance = args.get(i).cloned();
            }
            "--force" => opts.force = true,
            _ => {}
        }
        i += 1;
    }
    sync_project(&opts, &CliReporter)?;
    Ok(())
}

fn cmd_build(args: &[String]) -> Result<(), String> {
    let mut opts = BuildOptions::default();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--manifest-path" => {
                i += 1;
                opts.manifest_path = args.get(i).map(PathBuf::from);
            }
            "--release" => opts.release = true,
            "--fat-jar" => opts.fat_jar = true,
            "--target" => {
                i += 1;
                if let Some(t) = args.get(i) {
                    opts.targets.push(t.clone());
                }
            }
            "--output" | "--out" | "-o" => {
                i += 1;
                opts.output_jar = args.get(i).map(PathBuf::from);
            }
            "--no-source-fallback" => {
                opts.source_fallback_override = Some(SourceFallbackMode::None);
            }
            "--strict-targets" => opts.strict_targets_override = Some(true),
            "--server" => {
                i += 1;
                opts.server_dir = args.get(i).map(PathBuf::from);
            }
            "--prism" => {
                i += 1;
                opts.prism_instance = args.get(i).cloned();
            }
            _ => {}
        }
        i += 1;
    }
    build_project(&opts, &CliReporter, None)?;
    Ok(())
}

fn cmd_deploy(args: &[String]) -> Result<(), String> {
    let mut opts = DeployOptions::default();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--jar" => {
                i += 1;
                opts.jar_path = args.get(i).map(PathBuf::from);
            }
            "--manifest-path" => {
                i += 1;
                opts.manifest_path = args.get(i).map(PathBuf::from);
            }
            "--server" => {
                i += 1;
                opts.server_dir = args.get(i).map(PathBuf::from);
            }
            "--prism" => {
                i += 1;
                opts.prism_instance = args.get(i).cloned();
            }
            _ => {}
        }
        i += 1;
    }
    deploy_project(&opts, &CliReporter)?;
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
    let mut fabric_rs_dep: Option<String> = None;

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

    create_new_mod(
        &target_dir,
        &mod_id,
        &mc_ver,
        fabric_rs_dep.as_deref(),
        &CliReporter,
    )
}

fn cmd_inspect(args: &[String]) -> Result<(), String> {
    let jar_path = args.first().ok_or("Usage: cargo fabric inspect <mod.jar>")?;
    let report = inspect_jar(PathBuf::from(jar_path).as_path())?;
    println!("=== JAR Inspection: {jar_path} ===");
    println!("Classes ({}):", report.classes.len());
    for c in &report.classes {
        println!("  - {c}");
    }
    println!("Natives ({}):", report.natives.len());
    for n in &report.natives {
        println!("  - {n}");
    }
    println!("Embedded Source Fallback: {}", report.has_source_fallback);
    if let Some(ref mod_json) = report.fabric_mod_json {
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
    let code = generate_bindings(&cls, manifest_opt, &CliReporter)?;
    if let Some(out) = out_opt {
        fs::write(&out, &code).map_err(|e| e.to_string())?;
        println!(">>> Wrote bindings to {}", out.display());
    } else {
        println!("{code}");
    }
    Ok(())
}

fn cmd_watch(args: &[String]) -> Result<(), String> {
    let mut opts = WatchOptions::default();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--manifest-path" => {
                i += 1;
                opts.manifest_path = args.get(i).map(PathBuf::from);
            }
            "--server" => {
                i += 1;
                opts.server_dir = args.get(i).map(PathBuf::from);
            }
            "--prism" => {
                i += 1;
                opts.prism_instance = args.get(i).cloned();
            }
            "--release" => opts.release = true,
            "--hot-reload" => opts.hot_reload = true,
            "--once" => opts.once = true,
            _ => {}
        }
        i += 1;
    }
    watch_project(&opts, &CliReporter, None)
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
        "watch" => cmd_watch(rest),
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
