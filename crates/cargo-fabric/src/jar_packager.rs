use std::collections::{BTreeMap, HashMap};
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

use fabric_rs_codegen::bootstrap_gen::{
    bootstrap_class_name, bridge_class_name, generate_native_bridge, generate_rust_bootstrap,
    loader_class_name, relocate_runtime_loader,
};
use fabric_rs_codegen::mixin_gen::{
    generate_mixin_class, generate_mixin_trampolines, generate_mixins_json, generate_refmap_json,
    mixin_trampoline_class,
};
use fabric_rs_codegen::subclass_gen::{
    generate_subclass_bytes, generate_subclass_trampolines, resolve_subclass_internal_name,
    subclass_trampoline_class,
};
use fabric_rs_core::access_widener::{AccessWidener, AccessWidenerEntry, AccessWidenerKind};
use fabric_rs_core::index::SdkIndex;
use fabric_rs_core::manifest::{FabricManifest, FabricModJson, SourceFallbackMode};
use fabric_rs_core::tiny::TinyMappings;
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

use crate::builder::BuiltBinary;
use crate::source_bundler::embed_source_fallback;
use crate::tree_shaker::{
    build_tree_shaken_mappings_bin, extract_metadata_from_binary, validate_sdk_metadata,
};
use crate::{CliReporter, ToolchainEvent, ToolchainReporter};

fn copy_dir_recursive<W: Write + std::io::Seek>(
    zip: &mut ZipWriter<W>,
    options: SimpleFileOptions,
    dir: &Path,
    prefix: &str,
) -> Result<(), String> {
    for entry in walkdir::WalkDir::new(dir).into_iter().flatten() {
        let path = entry.path();
        if path.is_file() {
            let rel = path.strip_prefix(dir).map_err(|e| e.to_string())?;
            let zip_path = format!("{prefix}/{}", rel.to_string_lossy().replace('\\', "/"));
            zip.start_file(&zip_path, options).map_err(|e| e.to_string())?;
            let data = fs::read(path).map_err(|e| e.to_string())?;
            zip.write_all(&data).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

/// Packages compiled native binaries, ONLY required `.class` handlers, `fabric.mod.json`,
/// optional mixins/access wideners/mappings, optional source fallback, and resources into a `.jar`.
#[allow(clippy::too_many_arguments)]
pub fn package_mod_jar(
    manifest_dir: &Path,
    pkg_name: &str,
    manifest: &FabricManifest,
    binaries: &[BuiltBinary],
    sdk_index: &SdkIndex,
    sdk_index_path: &Path,
    mappings: Option<&TinyMappings>,
    output_jar: &Path,
    source_fallback_override: Option<SourceFallbackMode>,
) -> Result<(), String> {
    package_mod_jar_with_reporter(
        manifest_dir,
        pkg_name,
        manifest,
        binaries,
        sdk_index,
        sdk_index_path,
        mappings,
        output_jar,
        source_fallback_override,
        &CliReporter,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn package_mod_jar_with_reporter(
    manifest_dir: &Path,
    pkg_name: &str,
    manifest: &FabricManifest,
    binaries: &[BuiltBinary],
    sdk_index: &SdkIndex,
    sdk_index_path: &Path,
    mappings: Option<&TinyMappings>,
    output_jar: &Path,
    source_fallback_override: Option<SourceFallbackMode>,
    reporter: &dyn ToolchainReporter,
) -> Result<(), String> {
    let primary = binaries
        .first()
        .ok_or_else(|| "At least one compiled binary is required".to_string())?;
    let primary_bytes = fs::read(&primary.path)
        .map_err(|e| format!("Failed to read {}: {e}", primary.path.display()))?;
    let meta = extract_metadata_from_binary(&primary_bytes);
    if let Some(warning) = validate_sdk_metadata(&meta, env!("CARGO_PKG_VERSION"))? {
        reporter.emit(ToolchainEvent::Warning(warning));
    }

    let clean_id = manifest.clean_id();
    let lib_stem = pkg_name.replace('-', "_");
    let java_ver = manifest.target_java_version();
    let fallback_mode = source_fallback_override.unwrap_or(manifest.build.source_fallback);
    let allow_source_fallback = fallback_mode != SourceFallbackMode::None;

    if let Some(parent) = output_jar.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let file = File::create(output_jar)
        .map_err(|e| format!("Failed to create JAR {}: {e}", output_jar.display()))?;
    let mut zip = ZipWriter::new(file);
    let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);

    // 1. Minimal isolated loader + RustBootstrap.class
    let loader_cls_bytes = relocate_runtime_loader(&clean_id, allow_source_fallback)?;
    let loader_path = format!("{}.class", loader_class_name(&clean_id));
    zip.start_file(&loader_path, options).map_err(|e| e.to_string())?;
    zip.write_all(&loader_cls_bytes).map_err(|e| e.to_string())?;

    let bootstrap_bytes = generate_rust_bootstrap(
        &manifest.id,
        &lib_stem,
        &clean_id,
        &meta.entrypoints,
        allow_source_fallback,
        java_ver,
    )?;
    let bootstrap_internal = bootstrap_class_name(&clean_id);
    let bootstrap_path = format!("{bootstrap_internal}.class");
    zip.start_file(&bootstrap_path, options).map_err(|e| e.to_string())?;
    zip.write_all(&bootstrap_bytes).map_err(|e| e.to_string())?;

    // 2. NativeBridge.class — emitted ONLY if the mod actually uses dynamic proxies/events
    if meta.uses_dynamic_bridge {
        let bridge_bytes = generate_native_bridge(&clean_id, java_ver)?;
        let bridge_path = format!("{}.class", bridge_class_name(&clean_id));
        zip.start_file(&bridge_path, options).map_err(|e| e.to_string())?;
        zip.write_all(&bridge_bytes).map_err(|e| e.to_string())?;
    }

    // 3. Mixin classes & JSON — emitted ONLY if the mod defines #[mixin]
    let mut mixin_json_names = Vec::new();
    if !meta.mixins.is_empty() {
        if let Some(tramp_bytes) = generate_mixin_trampolines(&clean_id, &meta.mixins, java_ver)? {
            let tramp_path = format!("{}.class", mixin_trampoline_class(&clean_id));
            zip.start_file(&tramp_path, options).map_err(|e| e.to_string())?;
            zip.write_all(&tramp_bytes).map_err(|e| e.to_string())?;
        }

        let mut refmap: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
        for mx in &meta.mixins {
            let cls_bytes = generate_mixin_class(
                &clean_id,
                mx,
                Some(sdk_index),
                java_ver,
                &mut refmap,
            )?;
            let short = mx
                .mixin_class
                .rsplit(['.', '/'])
                .next()
                .unwrap_or(&mx.mixin_class);
            let cls_path = format!("dev/fabricrs/mod_{clean_id}/mixins/{short}.class");
            zip.start_file(&cls_path, options).map_err(|e| e.to_string())?;
            zip.write_all(&cls_bytes).map_err(|e| e.to_string())?;
        }

        let has_refmap = !refmap.is_empty();
        if has_refmap {
            let refmap_path = format!("{clean_id}.refmap.json");
            let refmap_json = serde_json::to_vec_pretty(&generate_refmap_json(&refmap))
                .map_err(|e| e.to_string())?;
            zip.start_file(&refmap_path, options).map_err(|e| e.to_string())?;
            zip.write_all(&refmap_json).map_err(|e| e.to_string())?;
        }

        let mixins_cfg = generate_mixins_json(&clean_id, &meta.mixins, java_ver, has_refmap);
        let mixins_json_name = format!("{clean_id}.mixins.json");
        let mixins_bytes = serde_json::to_vec_pretty(&mixins_cfg).map_err(|e| e.to_string())?;
        zip.start_file(&mixins_json_name, options)
            .map_err(|e| e.to_string())?;
        zip.write_all(&mixins_bytes).map_err(|e| e.to_string())?;
        mixin_json_names.push(mixins_json_name);
    }

    // 4. Custom Subclasses — emitted ONLY for #[subclass] definitions in the mod
    if !meta.subclasses.is_empty() {
        if let Some(tramp_bytes) =
            generate_subclass_trampolines(&clean_id, &meta.subclasses, java_ver)?
        {
            let tramp_path = format!("{}.class", subclass_trampoline_class(&clean_id));
            zip.start_file(&tramp_path, options).map_err(|e| e.to_string())?;
            zip.write_all(&tramp_bytes).map_err(|e| e.to_string())?;
        }

        for sub in &meta.subclasses {
            let sub_bytes = generate_subclass_bytes(&clean_id, sub, Some(sdk_index), java_ver)?;
            let sub_internal = resolve_subclass_internal_name(&clean_id, &sub.java_class_name);
            let sub_path = format!("{sub_internal}.class");
            zip.start_file(&sub_path, options).map_err(|e| e.to_string())?;
            zip.write_all(&sub_bytes).map_err(|e| e.to_string())?;
        }
    }

    // 5. Access Widener — emitted ONLY if configured or declared via #[access_widener]
    let mut aw_filename: Option<String> = None;
    let mut aw_combined = if let Some(ref aw_rel) = manifest.access_widener {
        let aw_path = manifest_dir.join(aw_rel);
        let aw_raw = fs::read_to_string(&aw_path)
            .map_err(|e| format!("Failed to read access widener {aw_path:?}: {e}"))?;
        Some(AccessWidener::parse(&aw_raw)?)
    } else {
        None
    };

    if !meta.access_wideners.is_empty() {
        let aw = aw_combined.get_or_insert_with(|| AccessWidener::new("named"));
        for rule in &meta.access_wideners {
            let kind = AccessWidenerKind::parse(&rule.access)?;
            match rule.target_kind.as_str() {
                "class" => aw.entries.push(AccessWidenerEntry::Class {
                    access: kind,
                    class_name: rule.owner.clone(),
                }),
                "method" => aw.entries.push(AccessWidenerEntry::Method {
                    access: kind,
                    owner: rule.owner.clone(),
                    name: rule.name.clone().unwrap_or_default(),
                    descriptor: rule.descriptor.clone().unwrap_or_default(),
                }),
                "field" => aw.entries.push(AccessWidenerEntry::Field {
                    access: kind,
                    owner: rule.owner.clone(),
                    name: rule.name.clone().unwrap_or_default(),
                    descriptor: rule.descriptor.clone().unwrap_or_default(),
                }),
                _ => {}
            }
        }
    }

    if let Some(mut aw) = aw_combined {
        if sdk_index.is_obfuscated {
            if let Some(m) = mappings {
                aw = aw.remap_to_intermediary(m);
            }
        } else {
            // Unobfuscated MC 26.x+ requires "official" or "named" namespace matching Fabric Loader
            aw.namespace = "official".to_string();
        }
        let aw_name = format!("{clean_id}.accesswidener");
        zip.start_file(&aw_name, options).map_err(|e| e.to_string())?;
        zip.write_all(aw.serialize().as_bytes())
            .map_err(|e| e.to_string())?;
        aw_filename = Some(aw_name);
    }

    // 6. fabric.mod.json
    let bootstrap_dot = bootstrap_internal.replace('/', ".");
    let mut entrypoints_map: HashMap<String, Vec<String>> = HashMap::new();
    entrypoints_map.insert("preLaunch".to_string(), vec![bootstrap_dot.clone()]);
    for ep in &meta.entrypoints {
        if ep.entry_type != "preLaunch" {
            let list = entrypoints_map.entry(ep.entry_type.clone()).or_default();
            if !list.contains(&bootstrap_dot) {
                list.push(bootstrap_dot.clone());
            }
        }
    }

    let mod_json = FabricModJson {
        schema_version: 1,
        id: manifest.id.clone(),
        version: manifest.version.clone().unwrap_or_else(|| "0.1.0".to_string()),
        name: manifest.name.clone().unwrap_or_else(|| manifest.id.clone()),
        description: manifest.description.clone(),
        authors: manifest.authors.clone(),
        contributors: manifest.contributors.clone(),
        contact: manifest.contact.clone(),
        license: manifest.license.clone(),
        icon: manifest.icon.clone(),
        environment: manifest.environment.clone(),
        entrypoints: entrypoints_map,
        mixins: mixin_json_names,
        access_widener: aw_filename,
        depends: manifest.depends.clone(),
        recommends: manifest.recommends.clone(),
        suggests: manifest.suggests.clone(),
        breaks: manifest.breaks.clone(),
        conflicts: manifest.conflicts.clone(),
        custom: manifest.custom.clone(),
    };
    let mod_json_bytes = serde_json::to_vec_pretty(&mod_json).map_err(|e| e.to_string())?;
    zip.start_file("fabric.mod.json", options)
        .map_err(|e| e.to_string())?;
    zip.write_all(&mod_json_bytes).map_err(|e| e.to_string())?;

    // 7. Tree-shaken mappings — emitted ONLY when target MC uses obfuscated Intermediary
    if sdk_index.is_obfuscated
        && let Some(full_map) = mappings {
            let (retained, map_bytes) =
                build_tree_shaken_mappings_bin(full_map, &primary_bytes, &meta, Some(sdk_index))?;
            reporter.emit(ToolchainEvent::StageStarted {
                stage: "packager".into(),
                detail: format!(
                    "Bundled tree-shaken mappings: {retained} classes ({} bytes)",
                    map_bytes.len()
                ),
            });
            zip.start_file("fabric_rs_mappings.bin", options)
                .map_err(|e| e.to_string())?;
            zip.write_all(&map_bytes).map_err(|e| e.to_string())?;
        }

    // 8. Native binaries under META-INF/natives/<platform>/<libname>
    for bin in binaries {
        let file_name = bin
            .path
            .file_name()
            .ok_or("Invalid compiled lib path")?
            .to_string_lossy();
        let dest = format!("META-INF/natives/{}/{}", bin.platform, file_name);
        let data = fs::read(&bin.path).map_err(|e| e.to_string())?;
        zip.start_file(&dest, options).map_err(|e| e.to_string())?;
        zip.write_all(&data).map_err(|e| e.to_string())?;
    }

    // 9. Source fallback under META-INF/flr-src/
    embed_source_fallback(&mut zip, options, manifest_dir, sdk_index_path, fallback_mode)?;

    // 10. Assets & Data + automatic MC 1.21.4+ / 26.3+ `items/<id>.json` item model definitions
    let assets_dir = manifest_dir.join("assets");
    if assets_dir.is_dir() {
        copy_dir_recursive(&mut zip, options, &assets_dir, "assets")?;
        if let Ok(ns_entries) = fs::read_dir(&assets_dir) {
            for ns_entry in ns_entries.flatten() {
                if !ns_entry.path().is_dir() {
                    continue;
                }
                let ns = ns_entry.file_name().to_string_lossy().to_string();
                let models_item = ns_entry.path().join("models").join("item");
                let items_dir = ns_entry.path().join("items");
                if models_item.is_dir()
                    && let Ok(models) = fs::read_dir(&models_item) {
                        for m in models.flatten() {
                            let mp = m.path();
                            if mp.extension().and_then(|s| s.to_str()) == Some("json") {
                                let stem = mp.file_stem().unwrap().to_string_lossy();
                                let explicit_item_def = items_dir.join(format!("{stem}.json"));
                                if !explicit_item_def.exists() {
                                    let zip_item = format!("assets/{ns}/items/{stem}.json");
                                    let json_def = format!(
                                        "{{\n  \"model\": {{\n    \"type\": \"minecraft:model\",\n    \"model\": \"{ns}:item/{stem}\"\n  }}\n}}\n"
                                    );
                                    zip.start_file(&zip_item, options).map_err(|e| e.to_string())?;
                                    zip.write_all(json_def.as_bytes()).map_err(|e| e.to_string())?;
                                }
                            }
                        }
                    }
            }
        }
    }

    let data_dir = manifest_dir.join("data");
    if data_dir.is_dir() {
        copy_dir_recursive(&mut zip, options, &data_dir, "data")?;
    }

    zip.finish().map_err(|e| e.to_string())?;
    Ok(())
}

pub fn default_output_jar_path(manifest_dir: &Path, manifest: &FabricManifest) -> PathBuf {
    if let Some(ref custom) = manifest.build.output_jar {
        let pb = PathBuf::from(custom);
        return if pb.is_relative() {
            manifest_dir.join(pb)
        } else {
            pb
        };
    }
    let ver = manifest.version.as_deref().unwrap_or("0.1.0");
    manifest_dir
        .join("target")
        .join("fabric")
        .join(format!("{}-{ver}.jar", manifest.clean_id()))
}
