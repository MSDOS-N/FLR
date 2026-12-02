//! Universal Rust compatibility layer and modding SDK for Minecraft **Fabric Loader** and **Fabric API**.
//!
//! > **Package vs. Library Name:** Published on `crates.io` as `fabric-rs-sdk` (with `[lib] name = "fabric_rs"`).
//! > Add `fabric-rs-sdk = "0.3"` to `Cargo.toml`, and import items with `use fabric_rs::prelude::*;`.
//!
//! # Architecture Overview
//!
//! `fabric_rs` pairs with the [`cargo-fabric`](https://crates.io/crates/cargo-fabric) build tool and
//! [`fabric-rs-macros`](https://crates.io/crates/fabric-rs-macros) to eliminate Gradle boilerplate:
//!
//! - **Entrypoints & Trampolines**: [`mod_init`], [`client_init`], [`server_init`], [`pre_launch`], and [`entrypoint`]
//!   generate `extern "system"` JNI callbacks protected by [`panic_guard`].
//! - **Frame-Scoped Runtime**: [`JvmContext`] manages cached class lookups, JNI local frames, and automatic runtime
//!   name remapping across obfuscated (`1.20.x–1.21.x`) and unobfuscated (`26.x+`) Minecraft releases.
//! - **Cross-Tick Ownership**: [`GlobalObject`] and [`GlobalHandle`] wrap `jni::objects::GlobalRef` safely as
//!   `Send + Sync` `'static` handles.
//! - **Custom Java Classes & Mixins**: [`subclass`] (`#[override_method]`), [`macro@mixin`] (`#[inject]`, `#[redirect]`,
//!   etc.), [`access_widener`], and compile-time [`bind_class!`] emit `FLRMET02` linker metadata so `cargo-fabric`
//!   synthesizes only the exact `.class` files required by your mod.
//!
//! # Quick Start
//!
//! ```rust,no_run
//! use fabric_rs::prelude::*;
//!
//! #[mod_init]
//! pub fn on_init(ctx: &mut JvmContext<'_>) -> Result<(), FabricError> {
//!     let gem = Registry::register_item(
//!         ctx,
//!         &id!("my_mod", "rust_gem"),
//!         ItemProperties::new().stacks_to(64).rarity(Rarity::Rare),
//!     )?;
//!     let gem_global = ctx.persist(&gem)?;
//!
//!     CreativeModeTabEvents::modify_output(ctx, &CreativeTabs::ingredients(), move |c, out| {
//!         let item: Item<'_> = gem_global.borrow(c)?;
//!         out.accept_item(c, &item)?;
//!         Ok(())
//!     })?;
//!     Ok(())
//! }
//! ```

#![allow(clippy::not_unsafe_ptr_arg_deref)]

pub use fabric_rs_core;
pub use fabric_rs_macros::{
    access_widener, accessor, bind_class, client_init, entrypoint, id, inject, invoker, mixin,
    mod_init, modify_arg, modify_return_value, modify_variable, override_method, pre_launch,
    redirect, server_init, subclass, wrap_operation,
};
pub use jni;

pub mod api;
pub mod error;
pub mod events;
pub mod hot_reload;
pub mod jni_cache;
pub mod mappings;
pub mod mixin;
pub mod panic_guard;
pub mod runtime;

/// Crate semver version of `fabric-rs-sdk`.
pub const SDK_VERSION: &str = env!("CARGO_PKG_VERSION");
/// Binary linker metadata protocol version expected by `cargo-fabric`.
pub const PROTOCOL_VERSION: u16 = fabric_rs_core::FLR_PROTOCOL_VERSION;

pub use error::FabricError;
pub use events::{
    active_closure_count, create_dynamic_proxy, register_fabric_event, void_closure,
    RustEventClosure,
};
pub use jni_cache::{
    CachedClass, CachedFieldId, CachedMethodId, CachedStaticFieldId, CachedStaticMethodId,
};
pub use mixin::{CallbackInfo, CallbackInfoReturnable};
pub use runtime::{
    Borrowed, EnvType, GlobalHandle, GlobalObject, JvmContext, McObject, ModRuntime,
};

/// Convenience re-exports of core runtime types, API wrappers, and proc-macros.
pub mod prelude {
    pub use crate::api::*;
    pub use crate::error::FabricError;
    pub use crate::events::{create_dynamic_proxy, register_fabric_event, void_closure};
    pub use crate::mixin::{CallbackInfo, CallbackInfoReturnable};
    pub use crate::runtime::{
        Borrowed, EnvType, GlobalHandle, GlobalObject, JvmContext, McObject, ModRuntime,
    };
    pub use fabric_rs_macros::{
        access_widener, accessor, bind_class, client_init, entrypoint, id, inject, invoker, mixin,
        mod_init, modify_arg, modify_return_value, modify_variable, override_method, pre_launch,
        redirect, server_init, subclass, wrap_operation,
    };
}
