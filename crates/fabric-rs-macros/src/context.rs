use std::path::PathBuf;
use std::sync::OnceLock;

use fabric_rs_core::index::SdkIndex;
use fabric_rs_core::manifest::FabricManifest;

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct MacroProjectContext {
    pub clean_id: String,
    pub mc_version: String,
    pub fabric_loader: Option<String>,
    pub fabric_api: Option<String>,
    pub manifest_dir: PathBuf,
}

static PROJECT_CTX: OnceLock<MacroProjectContext> = OnceLock::new();
static SDK_INDEX: OnceLock<Option<SdkIndex>> = OnceLock::new();

pub fn project_context() -> &'static MacroProjectContext {
    PROJECT_CTX.get_or_init(|| {
        let manifest_dir = std::env::var("CARGO_MANIFEST_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|_| PathBuf::from("."));
        let cargo_toml = manifest_dir.join("Cargo.toml");
        if let Ok((pkg_name, manifest)) = FabricManifest::from_cargo_toml(&cargo_toml) {
            let clean_id = manifest.clean_id();
            let mc_version = manifest.toolchain.mc_version;
            let fabric_loader = manifest.toolchain.fabric_loader;
            let fabric_api = manifest.toolchain.fabric_api;
            let _ = pkg_name;
            return MacroProjectContext {
                clean_id,
                mc_version,
                fabric_loader,
                fabric_api,
                manifest_dir,
            };
        }

        let fallback_name = std::env::var("CARGO_PKG_NAME").unwrap_or_else(|_| "rust_mod".to_string());
        let clean_id = fallback_name
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '_' {
                    c.to_ascii_lowercase()
                } else {
                    '_'
                }
            })
            .collect();

        MacroProjectContext {
            clean_id,
            mc_version: "26.3".to_string(),
            fabric_loader: None,
            fabric_api: None,
            manifest_dir,
        }
    })
}

pub fn sdk_index() -> Option<&'static SdkIndex> {
    SDK_INDEX
        .get_or_init(|| {
            if let Ok(explicit) = std::env::var("FLR_SDK_INDEX")
                && let Ok(idx) = SdkIndex::load_from_file(&PathBuf::from(explicit)) {
                    return Some(idx);
                }

            let ctx = project_context();
            let local_idx = ctx.manifest_dir.join(".flr").join("sdk.flridx");
            let mut local_fallback: Option<SdkIndex> = None;
            if local_idx.is_file()
                && let Ok(idx) = SdkIndex::load_from_file(&local_idx)
            {
                if idx.mc_version == ctx.mc_version {
                    return Some(idx);
                }
                local_fallback = Some(idx);
            }

            if let Ok(home) = std::env::var("HOME") {
                let cache_dir = PathBuf::from(home).join(".cache").join("flr").join("index");
                let key_exact = cache_dir.join(format!("mc_{}.flridx", ctx.mc_version));
                if key_exact.is_file()
                    && let Ok(idx) = SdkIndex::load_from_file(&key_exact)
                {
                    return Some(idx);
                }
            }
            local_fallback
        })
        .as_ref()
}
