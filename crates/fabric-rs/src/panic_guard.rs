//! Panic and [`FabricError`] boundary guards that convert Rust failures into Java `RuntimeException`s
//! before returning across JNI.
//!
//! # Unwind & Poison Safety Contract
//!
//! [`catch_and_throw_unit`] and [`catch_and_throw_obj`] wrap callbacks with
//! [`std::panic::AssertUnwindSafe`] so unwinding never crosses the `extern "system"` FFI ABI
//! boundary (which is immediate UB in Rust). If a callback panics while holding a `std::sync::Mutex`
//! or `RwLock` (or mutating shared state), standard Rust poisoning remains active for subsequent
//! Java -> Rust calls; mods should avoid catching panics to keep shared locks unlocked across
//! partial mutations, and prefer returning `Err(FabricError::...)` for recoverable errors.

use std::any::Any;
use std::panic::{catch_unwind, AssertUnwindSafe};

use jni::objects::JObject;
use jni::sys::jobject;
use jni::JNIEnv;

use crate::error::FabricError;

fn format_panic_payload(payload: Box<dyn Any + Send>) -> String {
    if let Some(s) = payload.downcast_ref::<&str>() {
        (*s).to_string()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else {
        "Unknown Rust panic".to_string()
    }
}

fn throw_if_not_pending(env: &mut JNIEnv, msg: &str) {
    if !env.exception_check().unwrap_or(false) {
        let _ = env.throw_new("java/lang/RuntimeException", msg);
    }
}

fn handle_outcome_error(env: &mut JNIEnv, err_msg: String) {
    eprintln!("{err_msg}");
    throw_if_not_pending(env, &err_msg);
}

/// Runs a `Result<(), FabricError>` closure across an FFI boundary, catching Rust panics and errors cleanly.
pub fn catch_and_throw_unit<F>(env: &mut JNIEnv, f: F)
where
    F: FnOnce(&mut JNIEnv) -> Result<(), FabricError>,
{
    let env_ptr = env as *mut JNIEnv;
    let outcome = catch_unwind(AssertUnwindSafe(|| {
        let env_ref = unsafe { &mut *env_ptr };
        f(env_ref)
    }));

    match outcome {
        Ok(Ok(())) => {}
        Ok(Err(err)) => handle_outcome_error(env, format!("[fabric-rs] {err}")),
        Err(payload) => handle_outcome_error(
            env,
            format!("[fabric-rs] Rust panic (shared mutexes touched before panic may be poisoned): {}", format_panic_payload(payload)),
        ),
    }
}

/// Runs a `Result<JObject, FabricError>` closure across an FFI boundary, returning null + throwing on failure.
pub fn catch_and_throw_obj<'a, F>(env: &mut JNIEnv<'a>, f: F) -> jobject
where
    F: FnOnce(&mut JNIEnv<'a>) -> Result<JObject<'a>, FabricError>,
{
    let env_ptr = env as *mut JNIEnv<'a>;
    let outcome = catch_unwind(AssertUnwindSafe(|| {
        let env_ref = unsafe { &mut *env_ptr };
        f(env_ref)
    }));

    match outcome {
        Ok(Ok(obj)) => obj.into_raw(),
        Ok(Err(err)) => {
            handle_outcome_error(env, format!("[fabric-rs] {err}"));
            std::ptr::null_mut()
        }
        Err(payload) => {
            handle_outcome_error(
                env,
                format!("[fabric-rs] Rust panic (shared mutexes touched before panic may be poisoned): {}", format_panic_payload(payload)),
            );
            std::ptr::null_mut()
        }
    }
}

/// Runs a background cleanup routine (such as `NativeBridge.nativeDropClosure` on JVM `Cleaner`)
/// without allowing Rust panics to unwind across FFI.
pub fn catch_unwind_cleanup<F>(label: &str, f: F)
where
    F: FnOnce(),
{
    if let Err(payload) = catch_unwind(AssertUnwindSafe(f)) {
        eprintln!(
            "[fabric-rs] Panic during {label}: {}",
            format_panic_payload(payload)
        );
    }
}
