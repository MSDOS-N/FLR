//! Compile-pass and compile-fail integration tests for Stage 5 macro validation,
//! standalone marker errors, `.flridx` Levenshtein hints, and typed parameters.

use std::path::PathBuf;
use std::process::Command;

use fabric_rs::jni::objects::JObject;
use fabric_rs::prelude::*;
use fabric_rs_core::metadata::{extract_metadata_from_bytes, FLR_PROTOCOL_VERSION};

// Direct compile-pass check inside this crate verifying backwards-compatible
// `&[JObject]` hooks, new typed parameter/return hooks, and SdkMeta emission.
#[mod_init]
pub fn dummy_test_entrypoint(_ctx: &mut JvmContext<'_>) -> Result<(), FabricError> {
    Ok(())
}

#[subclass(
    extends = "net.minecraft.world.level.block.Block",
    name = "TypedTestBlock",
    validate = false
)]
pub mod typed_test_block {
    use super::*;

    #[override_method(
        name = "useWithoutItem",
        desc = "(Lnet/minecraft/world/level/block/state/BlockState;Lnet/minecraft/world/level/Level;Lnet/minecraft/core/BlockPos;Lnet/minecraft/world/entity/player/Player;Lnet/minecraft/world/phys/BlockHitResult;)Lnet/minecraft/world/InteractionResult;"
    )]
    pub fn on_use_typed<'local>(
        ctx: &mut JvmContext<'local>,
        _this: &JObject<'local>,
        _state: &BlockState<'local>,
        _level: &Level<'local>,
        pos: &BlockPos<'local>,
        _player: &Player<'local>,
        _hit: &BlockHitResult<'local>,
    ) -> Result<InteractionResult, FabricError> {
        let (_x, _y, _z) = pos.coords(ctx)?;
        Ok(InteractionResult::Pass)
    }

    #[override_method(name = "isSignalSource", desc = "(Lnet/minecraft/world/level/block/state/BlockState;)Z")]
    pub fn is_signal_typed(
        _ctx: &mut JvmContext<'_>,
        _this: JObject<'_>,
        _state: &BlockState<'_>,
    ) -> Result<bool, FabricError> {
        Ok(true)
    }

    #[override_method(name = "legacyHook", desc = "(I)V")]
    pub fn legacy_slice_hook<'local>(
        _ctx: &mut JvmContext<'local>,
        _this: JObject<'local>,
        _args: &[JObject<'local>],
    ) -> Result<JObject<'local>, FabricError> {
        Ok(JObject::null())
    }
}

#[mixin(target = "net.minecraft.world.entity.LivingEntity", validate = false)]
pub mod typed_test_mixin {
    use super::*;

    #[inject(method = "hurtServer", desc = "(Lnet/minecraft/server/level/ServerLevel;Lnet/minecraft/world/damagesource/DamageSource;F)Z", at = "HEAD", cancellable = true)]
    pub fn on_hurt_typed(
        _ctx: &mut JvmContext<'_>,
        _this: JObject<'_>,
        _cb: &CallbackInfo<'_>,
        _level: &ServerLevel<'_>,
        _src: &JObject<'_>,
        _amount: f32,
    ) -> Result<(), FabricError> {
        Ok(())
    }

    #[modify_return_value(method = "isFallFlying", desc = "()Z")]
    pub fn modify_ret_bool(
        _ctx: &mut JvmContext<'_>,
        _this: JObject<'_>,
        val: bool,
    ) -> bool {
        val
    }
}

#[test]
fn sdk_meta_is_extracted_from_compiled_test_binary() {
    let exe = std::env::current_exe().expect("current test binary");
    let bytes = std::fs::read(&exe).expect("read test binary");
    let meta = extract_metadata_from_bytes(&bytes);
    assert_eq!(meta.protocol_version, Some(FLR_PROTOCOL_VERSION));
    assert_eq!(meta.sdk_version.as_deref(), Some(env!("CARGO_PKG_VERSION")));
    assert!(meta
        .subclasses
        .iter()
        .any(|s| s.java_class_name.ends_with("TypedTestBlock") && s.methods.len() == 3));
    assert!(meta
        .mixins
        .iter()
        .any(|m| m.target_class == "net/minecraft/world/entity/LivingEntity" && m.methods.len() == 2));
}

#[test]
fn macro_compile_fail_and_flridx_validation_work() {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let workspace_root = manifest_dir
        .parent()
        .and_then(|p| p.parent())
        .expect("workspace root");
    let target_dir = workspace_root.join("target");

    let tmp_dir = std::env::temp_dir().join(format!("flr_macro_test_{}", std::process::id()));
    let src_dir = tmp_dir.join("src");
    let _ = std::fs::remove_dir_all(&tmp_dir);
    std::fs::create_dir_all(&src_dir).expect("create temp crate dir");

    let cargo_toml = format!(
        r#"[package]
name = "flr_macro_probe"
version = "0.1.0"
edition = "2024"

[workspace]

[dependencies]
fabric-rs-sdk = {{ path = "{}" }}

[package.metadata.fabric]
mod_id = "flr_macro_probe"
name = "Probe"

[package.metadata.fabric.toolchain]
minecraft_version = "26.3"
"#,
        manifest_dir.display()
    );
    std::fs::write(tmp_dir.join("Cargo.toml"), cargo_toml).expect("write Cargo.toml");

    let run_check = |code: &str, envs: &[(&str, &str)]| -> (bool, String) {
        std::fs::write(src_dir.join("lib.rs"), code).expect("write probe lib.rs");
        let mut cmd = Command::new("cargo");
        cmd.arg("check")
            .arg("--offline")
            .arg("--manifest-path")
            .arg(tmp_dir.join("Cargo.toml"))
            .env("CARGO_TARGET_DIR", &target_dir);
        cmd.env_remove("FLR_SDK_INDEX");
        cmd.env_remove("FLR_STRICT_VALIDATE");
        for &(k, v) in envs {
            cmd.env(k, v);
        }
        let out = cmd.output().expect("run cargo check");
        let combined = format!(
            "{}\n{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        (out.status.success(), combined)
    };

    // 1. Standalone #[inject] outside #[mixin] must emit compile_error!
    let (ok1, msg1) = run_check(
        r#"
use fabric_rs::prelude::*;
#[inject(method = "tick")]
pub fn orphan() {}
"#,
        &[],
    );
    assert!(!ok1, "standalone #[inject] unexpectedly compiled:\n{msg1}");
    assert!(msg1.contains("can only be used on functions inside a #[mixin] or #[subclass] module"), "{msg1}");

    // 2. Standalone #[override_method] outside #[subclass] must emit compile_error!
    let (ok2, msg2) = run_check(
        r#"
use fabric_rs::prelude::*;
#[override_method(name = "tick", desc = "()V")]
pub fn orphan_override() {}
"#,
        &[],
    );
    assert!(!ok2, "standalone #[override_method] unexpectedly compiled:\n{msg2}");
    assert!(msg2.contains("#[override_method]"), "{msg2}");

    // 3. Incompatible typed parameter against descriptor must fail at compile time
    let (ok3, msg3) = run_check(
        r#"
use fabric_rs::prelude::*;
#[subclass(extends = "net.minecraft.world.level.block.Block", validate = false)]
pub mod bad_param {
    use super::*;
    #[override_method(name = "stepOn", desc = "(Lnet/minecraft/world/level/Level;Lnet/minecraft/core/BlockPos;Lnet/minecraft/world/level/block/state/BlockState;Lnet/minecraft/world/entity/Entity;)V")]
    pub fn bad(ctx: &mut JvmContext<'_>, this: JObject<'_>, _lvl: i32, _pos: &BlockPos<'_>, _st: &BlockState<'_>, _e: &Entity<'_>) {}
}
"#,
        &[],
    );
    assert!(!ok3, "mismatched typed parameter unexpectedly compiled:\n{msg3}");
    assert!(msg3.contains("does not match JVM descriptor type"), "{msg3}");

    // 4-6. Run .flridx validation tests if mc_26.3.flridx exists in ~/.cache/flr/index
    if let Ok(home) = std::env::var("HOME") {
        let idx26 = PathBuf::from(&home).join(".cache/flr/index/mc_26.3.flridx");
        let idx20 = PathBuf::from(&home).join(".cache/flr/index/mc_1.20.1.flridx");
        if idx26.is_file() {
            let idx26_s = idx26.to_string_lossy().to_string();
            // 4. Typo in superclass name -> compile error with "Did you mean"
            let (ok4, msg4) = run_check(
                r#"
use fabric_rs::prelude::*;
#[subclass(extends = "net.minecraft.world.level.block.Blockk")]
pub mod typo_block {}
"#,
                &[("FLR_SDK_INDEX", &idx26_s), ("FLR_STRICT_VALIDATE", "1")],
            );
            assert!(!ok4, "typo superclass unexpectedly compiled:\n{msg4}");
            assert!(msg4.contains("Unknown class") && msg4.contains("Did you mean"), "{msg4}");

            // 5. Wrong descriptor on valid method -> overload hint
            let (ok5, msg5) = run_check(
                r#"
use fabric_rs::prelude::*;
#[subclass(extends = "net.minecraft.world.level.block.Block")]
pub mod wrong_desc {
    use super::*;
    #[override_method(name = "useWithoutItem", desc = "()V")]
    pub fn u(_c: &mut JvmContext<'_>, _t: JObject<'_>) {}
}
"#,
                &[("FLR_SDK_INDEX", &idx26_s), ("FLR_STRICT_VALIDATE", "1")],
            );
            assert!(!ok5, "wrong descriptor unexpectedly compiled:\n{msg5}");
            assert!(msg5.contains("Available signatures"), "{msg5}");
        }

        // 6. Version mismatch (1.20.1 index while Cargo.toml says 26.3, no FLR_STRICT_VALIDATE) -> skipped cleanly
        if idx20.is_file() {
            let idx20_s = idx20.to_string_lossy().to_string();
            let (ok6, msg6) = run_check(
                r#"
use fabric_rs::jni::objects::JObject;
use fabric_rs::prelude::*;
#[subclass(extends = "net.minecraft.world.level.block.Block")]
pub mod cross_ver_ok {
    use super::*;
    #[override_method(name = "useWithoutItem", desc = "(Lnet/minecraft/world/level/block/state/BlockState;Lnet/minecraft/world/level/Level;Lnet/minecraft/core/BlockPos;Lnet/minecraft/world/entity/player/Player;Lnet/minecraft/world/phys/BlockHitResult;)Lnet/minecraft/world/InteractionResult;")]
    pub fn u<'a>(_ctx: &mut JvmContext<'a>, _t: JObject<'a>, _s: &BlockState<'a>, _l: &Level<'a>, _p: &BlockPos<'a>, _pl: &Player<'a>, _h: &BlockHitResult<'a>) -> Result<InteractionResult, FabricError> {
        Ok(InteractionResult::Pass)
    }
}
"#,
                &[("FLR_SDK_INDEX", &idx20_s)],
            );
            assert!(ok6, "mismatched index should skip validation cleanly without false error:\n{msg6}");

            // 7. Strict mixin hook method typo -> "Did you mean" with FLR_STRICT_VALIDATE=1
            let (ok7, msg7) = run_check(
                r#"
use fabric_rs::jni::objects::JObject;
use fabric_rs::prelude::*;
#[mixin(target = "net.minecraft.world.entity.LivingEntity")]
pub mod bad_mixin {
    use super::*;
    #[inject(method = "hurtServre", at = "HEAD")]
    pub fn on_hurt(_c: &mut JvmContext<'_>, _t: JObject<'_>, _cb: CallbackInfo<'_>) {}
}
"#,
                &[("FLR_SDK_INDEX", &idx26.to_string_lossy()), ("FLR_STRICT_VALIDATE", "1")],
            );
            assert!(!ok7, "mixin method typo unexpectedly compiled:\n{msg7}");
            assert!(msg7.contains("Did you mean") || msg7.contains("hurtServer"), "{msg7}");
        }
    }

    let _ = std::fs::remove_dir_all(&tmp_dir);
}
