//! Unified error type for JNI calls, Java exceptions, and version checks.

use thiserror::Error;

/// Unified error type returned by `fabric-rs` JNI and Fabric/Minecraft wrappers.
#[derive(Debug, Error)]
pub enum FabricError {
    #[error("JNI error: {0}")]
    Jni(#[from] jni::errors::Error),

    #[error("Java exception: {0}")]
    JavaException(String),

    #[error("Mapping error: {0}")]
    Mapping(String),

    #[error("Invalid argument: {0}")]
    InvalidArgument(String),

    #[error("Unsupported Minecraft/Fabric API on this version: {0}")]
    UnsupportedVersion(String),

    #[error("Internal runtime error: {0}")]
    Internal(String),
}
