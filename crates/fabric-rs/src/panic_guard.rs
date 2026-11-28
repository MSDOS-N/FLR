//! Panic and [`FabricError`] boundary guards that convert Rust failures into Java `RuntimeException`s
//! before returning across JNI.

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
        Ok(Err(err)) => {
            let msg = format!("[fabric-rs] {err}");
            eprintln!("{msg}");
            throw_if_not_pending(env, &msg);
        }
        Err(payload) => {
            let msg = format!("[fabric-rs] Rust panic: {}", format_panic_payload(payload));
            eprintln!("{msg}");
            throw_if_not_pending(env, &msg);
        }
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
            let msg = format!("[fabric-rs] {err}");
            eprintln!("{msg}");
            throw_if_not_pending(env, &msg);
            std::ptr::null_mut()
        }
        Err(payload) => {
            let msg = format!("[fabric-rs] Rust panic: {}", format_panic_payload(payload));
            eprintln!("{msg}");
            throw_if_not_pending(env, &msg);
            std::ptr::null_mut()
        }
    }
}
