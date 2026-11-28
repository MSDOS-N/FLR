use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use fabric_rs_core::manifest::SourceFallbackMode;
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

fn copy_crate_sources_to_zip<W: Write + std::io::Seek>(
    zip: &mut ZipWriter<W>,
    options: SimpleFileOptions,
    src_dir: &Path,
    zip_prefix: &str,
    rewritten_cargo_toml: Option<&str>,
) -> Result<(), String> {
    let walker = walkdir::WalkDir::new(src_dir).into_iter().filter_entry(|entry| {
        if entry.depth() == 0 {
            return true;
        }
        let name = entry.file_name().to_string_lossy();
        if matches!(
            name.as_ref(),
            "target" | ".flr" | ".flr-deps" | ".git" | ".gradle" | "node_modules"
        ) {
            return false;
        }
        // Skip foreign non-Cargo reference trees (e.g., upstream Java/Gradle source dumps)
        if entry.file_type().is_dir()
            && (entry.path().join("build.gradle").exists()
                || entry.path().join("build.gradle.kts").exists()
                || entry.path().join("settings.gradle").exists()
                || entry.path().join("pom.xml").exists())
        {
            return false;
        }
        true
    });
    for entry in walker.flatten() {
        let path = entry.path();
        let rel = path.strip_prefix(src_dir).map_err(|e| e.to_string())?;
        let rel_str = rel.to_string_lossy().replace('\\', "/");
        if rel_str.is_empty() || rel_str.ends_with(".jar") {
            continue;
        }
        if path.is_file() {
            let zip_path = format!("{zip_prefix}/{rel_str}");
            zip.start_file(&zip_path, options).map_err(|e| e.to_string())?;
            if rel_str == "Cargo.toml" {
                if let Some(custom) = rewritten_cargo_toml {
                    zip.write_all(custom.as_bytes()).map_err(|e| e.to_string())?;
                    continue;
                }
            }
            let bytes = fs::read(path).map_err(|e| e.to_string())?;
            zip.write_all(&bytes).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

/// Resolves workspace inheritance (`version.workspace = true`, etc.) and rewrites local `path = "..."`
/// dependencies so the bundled source tree under `META-INF/flr-src/` builds completely standalone.
fn rewrite_cargo_toml_standalone(
    crate_dir: &Path,
    workspace_toml: Option<&toml::Value>,
    dep_rewrite_map: &HashMap<String, String>,
    is_root_mod: bool,
) -> Result<String, String> {
    let raw = fs::read_to_string(crate_dir.join("Cargo.toml")).map_err(|e| e.to_string())?;
    let mut doc: toml::Value = toml::from_str(&raw).map_err(|e| e.to_string())?;

    let ws_pkg = workspace_toml
        .and_then(|w| w.get("workspace"))
        .and_then(|w| w.get("package"));
    let ws_deps = workspace_toml
        .and_then(|w| w.get("workspace"))
        .and_then(|w| w.get("dependencies"));

    if let Some(pkg) = doc.get_mut("package").and_then(|v| v.as_table_mut()) {
        let ws_keys: Vec<String> = pkg
            .iter()
            .filter_map(|(k, v)| {
                let is_ws = v
                    .as_table()
                    .and_then(|t| t.get("workspace"))
                    .and_then(|b| b.as_bool())
                    == Some(true);
                if is_ws {
                    Some(k.clone())
                } else {
                    None
                }
            })
            .collect();
        for field in ws_keys {
            if let Some(val) = ws_pkg.and_then(|p| p.get(&field)).cloned() {
                pkg.insert(field, val);
            } else {
                pkg.remove(&field);
            }
        }
    }

    for section in ["dependencies", "dev-dependencies", "build-dependencies"] {
        if let Some(deps_tbl) = doc.get_mut(section).and_then(|v| v.as_table_mut()) {
            let keys: Vec<String> = deps_tbl.keys().cloned().collect();
            for dep_name in keys {
                let mut val = deps_tbl.get(&dep_name).cloned().unwrap();
                if let Some(tbl) = val.as_table_mut() {
                    if tbl.get("workspace").and_then(|b| b.as_bool()) == Some(true) {
                        tbl.remove("workspace");
                        if let Some(ws_entry) = ws_deps.and_then(|d| d.get(&dep_name)) {
                            match ws_entry {
                                toml::Value::String(s) => {
                                    tbl.insert("version".to_string(), toml::Value::String(s.clone()));
                                }
                                toml::Value::Table(wt) => {
                                    for (k, v) in wt {
                                        tbl.entry(k.clone()).or_insert_with(|| v.clone());
                                    }
                                }
                                _ => {}
                            }
                        }
                    }
                    if tbl.contains_key("path") {
                        if let Some(new_rel) = dep_rewrite_map.get(&dep_name) {
                            tbl.insert("path".to_string(), toml::Value::String(new_rel.clone()));
                        }
                    }
                }
                deps_tbl.insert(dep_name, val);
            }
        }
    }

    if is_root_mod {
        // Ensure Cargo never walks up looking for a parent workspace in cache dirs
        if let Some(root_tbl) = doc.as_table_mut() {
            root_tbl
                .entry("workspace")
                .or_insert_with(|| toml::Value::Table(toml::map::Map::new()));
        }
    }

    toml::to_string_pretty(&doc).map_err(|e| e.to_string())
}

fn find_workspace_toml(start_dir: &Path) -> Option<toml::Value> {
    let mut cur = Some(start_dir);
    while let Some(dir) = cur {
        let candidate = dir.join("Cargo.toml");
        if candidate.is_file() {
            if let Ok(txt) = fs::read_to_string(&candidate) {
                if let Ok(val) = toml::from_str::<toml::Value>(&txt) {
                    if val.get("workspace").is_some() {
                        return Some(val);
                    }
                }
            }
        }
        cur = dir.parent();
    }
    None
}

fn collect_local_path_deps(
    crate_dir: &Path,
    ws_toml: Option<&toml::Value>,
    out: &mut HashMap<String, PathBuf>,
    visited: &mut HashSet<PathBuf>,
) {
    let Ok(canon) = crate_dir.canonicalize() else {
        return;
    };
    if !visited.insert(canon.clone()) {
        return;
    }
    let Ok(raw) = fs::read_to_string(canon.join("Cargo.toml")) else {
        return;
    };
    let Ok(doc) = toml::from_str::<toml::Value>(&raw) else {
        return;
    };
    let ws_deps = ws_toml
        .and_then(|w| w.get("workspace"))
        .and_then(|w| w.get("dependencies"));

    if let Some(deps) = doc.get("dependencies").and_then(|v| v.as_table()) {
        for (name, val) in deps {
            let mut path_str = val
                .as_table()
                .and_then(|t| t.get("path"))
                .and_then(|p| p.as_str())
                .map(str::to_string);
            if path_str.is_none()
                && val
                    .as_table()
                    .and_then(|t| t.get("workspace"))
                    .and_then(|b| b.as_bool())
                    == Some(true)
            {
                path_str = ws_deps
                    .and_then(|d| d.get(name))
                    .and_then(|v| v.as_table())
                    .and_then(|t| t.get("path"))
                    .and_then(|p| p.as_str())
                    .map(str::to_string);
            }
            if let Some(p_rel) = path_str {
                let resolved = canon.join(p_rel);
                if resolved.is_dir() {
                    out.insert(name.clone(), resolved.clone());
                    collect_local_path_deps(&resolved, ws_toml, out, visited);
                }
            }
        }
    }
}

/// Bundles Rust mod sources into `META-INF/flr-src/` inside the `.jar` according to `mode`.
pub fn embed_source_fallback<W: Write + std::io::Seek>(
    zip: &mut ZipWriter<W>,
    options: SimpleFileOptions,
    manifest_dir: &Path,
    sdk_index_path: &Path,
    mode: SourceFallbackMode,
) -> Result<(), String> {
    if mode == SourceFallbackMode::None {
        return Ok(());
    }

    if mode == SourceFallbackMode::Thin {
        return copy_crate_sources_to_zip(zip, options, manifest_dir, "META-INF/flr-src", None);
    }

    // Self-contained mode: bundle local path dependencies under `.flr-deps/<dep>/` and rewrite Cargo.toml
    let ws_toml = find_workspace_toml(manifest_dir);
    let mut local_deps = HashMap::new();
    let mut visited = HashSet::new();
    collect_local_path_deps(manifest_dir, ws_toml.as_ref(), &mut local_deps, &mut visited);

    let mut root_rewrite = HashMap::new();
    for dep_name in local_deps.keys() {
        root_rewrite.insert(dep_name.clone(), format!(".flr-deps/{dep_name}"));
    }
    let root_cargo = rewrite_cargo_toml_standalone(
        manifest_dir,
        ws_toml.as_ref(),
        &root_rewrite,
        true,
    )?;
    copy_crate_sources_to_zip(
        zip,
        options,
        manifest_dir,
        "META-INF/flr-src",
        Some(&root_cargo),
    )?;

    for (dep_name, dep_dir) in &local_deps {
        let mut dep_rewrite = HashMap::new();
        for other_name in local_deps.keys() {
            dep_rewrite.insert(other_name.clone(), format!("../{other_name}"));
        }
        let dep_ws = find_workspace_toml(dep_dir).or_else(|| ws_toml.clone());
        let rewritten = rewrite_cargo_toml_standalone(
            dep_dir,
            dep_ws.as_ref(),
            &dep_rewrite,
            false,
        )?;
        copy_crate_sources_to_zip(
            zip,
            options,
            dep_dir,
            &format!("META-INF/flr-src/.flr-deps/{dep_name}"),
            Some(&rewritten),
        )?;
    }

    // Bundle SDK index inside META-INF/flr-src/.flr/sdk.flridx so bind_class! works cleanly offline
    if sdk_index_path.is_file() {
        let idx_bytes = fs::read(sdk_index_path).map_err(|e| e.to_string())?;
        zip.start_file("META-INF/flr-src/.flr/sdk.flridx", options)
            .map_err(|e| e.to_string())?;
        zip.write_all(&idx_bytes).map_err(|e| e.to_string())?;
    }

    Ok(())
}
