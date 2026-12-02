//! Unit & safety regression tests for `fabric-rs-sdk` Stage 1-3 runtime primitives.

use std::sync::atomic::{AtomicUsize, Ordering};

use fabric_rs::error::FabricError;
use fabric_rs::mappings::{flr_debug_enabled, mappings_stats};
use fabric_rs::panic_guard::catch_unwind_cleanup;
use fabric_rs::runtime::{Borrowed, McObject, ModRuntime};
use fabric_rs::{active_closure_count, PROTOCOL_VERSION, SDK_VERSION};
use fabric_rs_core::{
    is_wrapper_supported_mc_version, java_version_for_mc, FLR_PROTOCOL_VERSION, SDK_CORE_VERSION,
};
use jni::objects::JObject;

struct DropCountingObj<'local> {
    raw: JObject<'local>,
    drops: &'static AtomicUsize,
}

impl<'local> AsRef<JObject<'local>> for DropCountingObj<'local> {
    fn as_ref(&self) -> &JObject<'local> {
        &self.raw
    }
}

impl<'local> McObject<'local> for DropCountingObj<'local> {
    const JAVA_CLASS: &'static str = "java/lang/Object";
    fn from_jobject(obj: JObject<'local>) -> Self {
        Self {
            raw: obj,
            drops: &DROP_COUNT,
        }
    }
}

impl Drop for DropCountingObj<'_> {
    fn drop(&mut self) {
        self.drops.fetch_add(1, Ordering::SeqCst);
    }
}

static DROP_COUNT: AtomicUsize = AtomicUsize::new(0);

#[test]
fn sdk_and_protocol_versions_match_core() {
    assert_eq!(SDK_VERSION, SDK_CORE_VERSION);
    assert_eq!(PROTOCOL_VERSION, FLR_PROTOCOL_VERSION);
    assert_eq!(PROTOCOL_VERSION, 3);
}

#[test]
fn borrowed_is_unwind_safe_and_never_runs_inner_drop() {
    DROP_COUNT.store(0, Ordering::SeqCst);
    let raw_obj = JObject::null();

    // Normal scope drop must not invoke inner `Drop`.
    {
        let borrowed: Borrowed<'_, '_, DropCountingObj<'_>> = Borrowed::new(&raw_obj);
        assert!(borrowed.as_ref().is_null());
    }
    assert_eq!(DROP_COUNT.load(Ordering::SeqCst), 0);

    // Unwind across panic inside closure holding `Borrowed` must not invoke inner `Drop`.
    let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _borrowed: Borrowed<'_, '_, DropCountingObj<'_>> = Borrowed::new(&raw_obj);
        panic!("simulated unwind");
    }));
    assert!(panicked.is_err());
    assert_eq!(DROP_COUNT.load(Ordering::SeqCst), 0);
}

#[test]
fn panic_guard_cleanup_and_errors_behave_cleanly() {
    let mut ran_cleanup = false;
    catch_unwind_cleanup("unit_test_ok", || {
        ran_cleanup = true;
    });
    assert!(ran_cleanup);

    catch_unwind_cleanup("unit_test_panic", || {
        panic!("boom in cleanup");
    });

    let err_ver = FabricError::UnsupportedVersion("1.19.4".into()).to_string();
    assert!(err_ver.contains("1.19.4"));
    let err_map = FabricError::Mapping("missing cls".into()).to_string();
    assert!(err_map.contains("missing cls"));
    assert_eq!(active_closure_count(), 0);
}

#[test]
fn runtime_registry_and_mappings_diagnostics_work_offline() {
    assert!(ModRuntime::get("nonexistent_mod").is_none());
    assert!(ModRuntime::unload("nonexistent_mod").is_none());

    let (loaded, class_count) = mappings_stats();
    assert!(!loaded);
    assert_eq!(class_count, 0);
    let _ = flr_debug_enabled();

    assert_eq!(java_version_for_mc("1.20.1"), 17);
    assert_eq!(java_version_for_mc("1.21.4"), 21);
    assert_eq!(java_version_for_mc("26.3"), 21);
    assert_eq!(java_version_for_mc("25w14craftmine"), 21);
    assert!(!is_wrapper_supported_mc_version("1.19.4"));
    assert!(is_wrapper_supported_mc_version("1.20.1"));
}

#[test]
fn hot_reload_session_swaps_cdylib_vtable_in_process() {
    use fabric_rs::hot_reload::HotReloadSession;
    use std::process::Command;

    let tmp_dir = std::env::temp_dir().join(format!("flr_hotreload_test_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp_dir);
    std::fs::create_dir_all(&tmp_dir).expect("create hot-reload temp dir");

    let ext = if cfg!(target_os = "windows") {
        "dll"
    } else if cfg!(target_os = "macos") {
        "dylib"
    } else {
        "so"
    };
    let lib_path = tmp_dir.join(format!("libhot_probe.{ext}"));
    let trigger_path = tmp_dir.join("reload.trigger");

    let compile_probe = |val: i32| {
        let src_path = tmp_dir.join("probe.rs");
        let code = format!(
            r#"
#[repr(C)]
pub struct HotReloadVTable {{
    pub abi_version: u32,
    pub on_tick: Option<extern "C" fn()>,
    pub on_command: Option<extern "C" fn(*const u8, usize) -> i32>,
}}

extern "C" fn cmd_handler(_ptr: *const u8, _len: usize) -> i32 {{
    {val}
}}

#[unsafe(no_mangle)]
pub extern "C" fn flr_hot_vtable() -> HotReloadVTable {{
    HotReloadVTable {{
        abi_version: 1,
        on_tick: None,
        on_command: Some(cmd_handler),
    }}
}}
"#
        );
        std::fs::write(&src_path, code).expect("write probe.rs");
        let out = Command::new("rustc")
            .args(["--edition", "2024", "--crate-type", "cdylib"])
            .arg(&src_path)
            .arg("-o")
            .arg(&lib_path)
            .output()
            .expect("invoke rustc on probe");
        assert!(
            out.status.success(),
            "rustc cdylib probe failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    };

    compile_probe(101);
    std::fs::write(&trigger_path, "1\n").expect("write initial trigger");

    let mut session =
        HotReloadSession::new(&lib_path, &trigger_path, "flr_hot_vtable").expect("create session");
    let vt1 = session.reload_now().expect("load v1");
    assert_eq!((vt1.on_command.unwrap())(std::ptr::null(), 0), 101);
    assert!(!session.poll_and_reload().expect("no-op poll"));

    // Sleep 20ms so filesystem mtime advances cleanly before writing v2
    std::thread::sleep(std::time::Duration::from_millis(20));
    compile_probe(202);
    std::fs::write(&trigger_path, "2\n").expect("write updated trigger");
    assert!(session.poll_and_reload().expect("reload v2"));
    let vt2 = session.vtable().expect("vtable present after reload");
    assert_eq!((vt2.on_command.unwrap())(std::ptr::null(), 0), 202);

    drop(session);
    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn hot_reload_session_v2_supports_v1_and_v2_telemetry() {
    use fabric_rs::hot_reload::{HotReloadSessionV2, HotReloadTelemetry};
    use std::process::Command;

    let tmp_dir = std::env::temp_dir().join(format!("flr_hotreload_v2_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp_dir);
    std::fs::create_dir_all(&tmp_dir).expect("create hot-reload v2 temp dir");

    let ext = if cfg!(target_os = "windows") {
        "dll"
    } else if cfg!(target_os = "macos") {
        "dylib"
    } else {
        "so"
    };
    let lib_path = tmp_dir.join(format!("libhot_probe_v2.{ext}"));
    let trigger_path = tmp_dir.join("reload.trigger");
    let src_path = tmp_dir.join("probe_v2.rs");
    let code = r#"
#[repr(C)]
#[derive(Clone, Copy)]
pub struct HotReloadTelemetry {
    pub active_closures: u64,
    pub reload_seq: u64,
    pub tick_count: u64,
}

#[repr(C)]
pub struct HotReloadVTableV2 {
    pub abi_version: u32,
    pub on_tick: Option<extern "C" fn()>,
    pub on_command: Option<extern "C" fn(*const u8, usize) -> i32>,
    pub on_graph_dispatch: Option<extern "C" fn(*const u8, usize) -> i32>,
    pub on_resource_sync: Option<extern "C" fn(*const u8, usize) -> i32>,
    pub active_telemetry: Option<extern "C" fn() -> HotReloadTelemetry>,
}

extern "C" fn telemetry_fn() -> HotReloadTelemetry {
    HotReloadTelemetry {
        active_closures: 7,
        reload_seq: 3,
        tick_count: 1200,
    }
}

extern "C" fn graph_fn(_ptr: *const u8, len: usize) -> i32 {
    len as i32
}

#[unsafe(no_mangle)]
pub extern "C" fn flr_hot_vtable() -> HotReloadVTableV2 {
    HotReloadVTableV2 {
        abi_version: 2,
        on_tick: None,
        on_command: None,
        on_graph_dispatch: Some(graph_fn),
        on_resource_sync: None,
        active_telemetry: Some(telemetry_fn),
    }
}
"#;
    std::fs::write(&src_path, code).expect("write probe_v2.rs");
    let out = Command::new("rustc")
        .args(["--edition", "2024", "--crate-type", "cdylib"])
        .arg(&src_path)
        .arg("-o")
        .arg(&lib_path)
        .output()
        .expect("invoke rustc on probe_v2");
    assert!(
        out.status.success(),
        "rustc v2 probe failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    std::fs::write(&trigger_path, "1\n").expect("write trigger");
    let mut session =
        HotReloadSessionV2::new(&lib_path, &trigger_path, "flr_hot_vtable").expect("create v2");
    let vt = session.reload_now().expect("load v2");
    assert_eq!(vt.abi_version, 2);
    assert_eq!((vt.on_graph_dispatch.unwrap())(std::ptr::null(), 42), 42);
    assert_eq!(
        session.telemetry(),
        Some(HotReloadTelemetry {
            active_closures: 7,
            reload_seq: 3,
            tick_count: 1200,
        })
    );

    drop(session);
    let _ = std::fs::remove_dir_all(&tmp_dir);
}
