//! Procedural macros for FLR v2 Minecraft Fabric mods.
//!
//! Normally consumed through [`fabric-rs-sdk`](https://crates.io/crates/fabric-rs-sdk) (`use fabric_rs::prelude::*;`).
//! Each attribute emits JNI-compatible `extern "system"` FFI entrypoints protected by `fabric_rs::panic_guard`
//! plus serialized `FLRMET02` metadata records in native linker sections (`.flr_meta` / `.flrmeta` / `__flr_meta`)
//! for [`cargo-fabric`](https://crates.io/crates/cargo-fabric) bytecode synthesis.

use proc_macro::TokenStream;

mod bindgen;
mod context;
mod entrypoints;
mod mixins;
mod section;
mod subclasses;
mod validate;

fn marker_outside_parent_error(attr_name: &str) -> TokenStream {
    syn::Error::new(
        proc_macro2::Span::call_site(),
        format!(
            "#[{attr_name}] is a marker attribute that can only be used on functions inside a #[mixin] or #[subclass] module"
        ),
    )
    .to_compile_error()
    .into()
}

/// Registers a Fabric `main` entrypoint (`net.fabricmc.api.ModInitializer`).
///
/// The annotated function must accept `&mut JvmContext<'_>` and return either `()` or `Result<(), FabricError>`.
///
/// ```rust,ignore
/// #[mod_init]
/// pub fn on_init(ctx: &mut JvmContext<'_>) -> Result<(), FabricError> {
///     Ok(())
/// }
/// ```
#[proc_macro_attribute]
pub fn mod_init(attr: TokenStream, item: TokenStream) -> TokenStream {
    entrypoints::expand_entrypoint("main", attr, item)
}

/// Registers a Fabric `client` entrypoint (`net.fabricmc.api.ClientModInitializer`).
#[proc_macro_attribute]
pub fn client_init(attr: TokenStream, item: TokenStream) -> TokenStream {
    entrypoints::expand_entrypoint("client", attr, item)
}

/// Registers a Fabric `server` entrypoint (`net.fabricmc.api.DedicatedServerModInitializer`).
#[proc_macro_attribute]
pub fn server_init(attr: TokenStream, item: TokenStream) -> TokenStream {
    entrypoints::expand_entrypoint("server", attr, item)
}

/// Registers a Fabric Loader `preLaunch` entrypoint (`net.fabricmc.loader.api.entrypoint.PreLaunchEntrypoint`).
#[proc_macro_attribute]
pub fn pre_launch(attr: TokenStream, item: TokenStream) -> TokenStream {
    entrypoints::expand_entrypoint("preLaunch", attr, item)
}

/// Registers a custom Fabric entrypoint key in `fabric.mod.json` (defaults to `"main"` if omitted).
///
/// ```rust,ignore
/// #[entrypoint("modmenu")]
/// pub fn on_modmenu(ctx: &mut JvmContext<'_>) -> Result<(), FabricError> {
///     Ok(())
/// }
/// ```
#[proc_macro_attribute]
pub fn entrypoint(attr: TokenStream, item: TokenStream) -> TokenStream {
    let custom_key = syn::parse::<syn::LitStr>(attr.clone())
        .map(|s| s.value())
        .unwrap_or_else(|_| "main".to_string());
    entrypoints::expand_entrypoint(&custom_key, TokenStream::new(), item)
}

/// Generates a SpongePowered Mixin class, trampoline native symbols, `<id>.mixins.json`, and optional refmap.
///
/// Supported attributes: `target = "<class>"` (required), `priority = <i32>`, `side = "common" | "client" | "server"`,
/// and `remap = <bool>`. Decorate hook functions inside the module with [`inject`], [`redirect`], [`modify_arg`],
/// [`modify_variable`], [`modify_return_value`], [`wrap_operation`], [`accessor`], or [`invoker`].
#[proc_macro_attribute]
pub fn mixin(attr: TokenStream, item: TokenStream) -> TokenStream {
    mixins::expand_mixin(attr, item)
}

/// Marks a hook function inside a [`mixin`] module as `@Inject`.
///
/// Attributes: `method`, `desc`, `at` (e.g. `"HEAD"`, `"RETURN"`, `"INVOKE"`), `at_value` / `target`,
/// `cancellable`, and `ordinal`.
#[proc_macro_attribute]
pub fn inject(_attr: TokenStream, _item: TokenStream) -> TokenStream {
    marker_outside_parent_error("inject")
}

/// Marks a hook function inside a [`mixin`] module as `@Redirect`.
#[proc_macro_attribute]
pub fn redirect(_attr: TokenStream, _item: TokenStream) -> TokenStream {
    marker_outside_parent_error("redirect")
}

/// Marks a hook function inside a [`mixin`] module as `@ModifyArg`.
#[proc_macro_attribute]
pub fn modify_arg(_attr: TokenStream, _item: TokenStream) -> TokenStream {
    marker_outside_parent_error("modify_arg")
}

/// Marks a hook function inside a [`mixin`] module as `@ModifyVariable`.
#[proc_macro_attribute]
pub fn modify_variable(_attr: TokenStream, _item: TokenStream) -> TokenStream {
    marker_outside_parent_error("modify_variable")
}

/// Marks a hook function inside a [`mixin`] module as `@ModifyReturnValue`.
#[proc_macro_attribute]
pub fn modify_return_value(_attr: TokenStream, _item: TokenStream) -> TokenStream {
    marker_outside_parent_error("modify_return_value")
}

/// Marks a hook function inside a [`mixin`] module as `@WrapOperation`.
#[proc_macro_attribute]
pub fn wrap_operation(_attr: TokenStream, _item: TokenStream) -> TokenStream {
    marker_outside_parent_error("wrap_operation")
}

/// Declares a Mixin `@Accessor` field getter/setter inside a [`mixin`] module.
#[proc_macro_attribute]
pub fn accessor(_attr: TokenStream, _item: TokenStream) -> TokenStream {
    marker_outside_parent_error("accessor")
}

/// Declares a Mixin `@Invoker` target method caller inside a [`mixin`] module.
#[proc_macro_attribute]
pub fn invoker(_attr: TokenStream, _item: TokenStream) -> TokenStream {
    marker_outside_parent_error("invoker")
}

/// Generates a concrete JVM subclass compiled at package time by `cargo-fabric`.
///
/// Attributes:
/// - `extends = "<java_superclass>"` (required)
/// - `name = "<ClassName>"` (optional; defaults to PascalCase module name under `dev/fabricrs/mod_<id>/sub/`)
/// - `constructors = ["(<args>)V", ...]`
/// - `interfaces = ["<iface>", ...]`
/// - `super_methods = ["name:(desc)ret", "alias=name:(desc)ret", ...]`
/// - `has_handle = true | false` (default `true`: adds `long flrHandle` state attachment helpers)
#[proc_macro_attribute]
pub fn subclass(attr: TokenStream, item: TokenStream) -> TokenStream {
    subclasses::expand_subclass(attr, item)
}

/// Overrides a JVM method inside a [`subclass`] module (`name = "..."`, `desc = "..."`, `static_method`, `super_call`, `optional`, `signature`).
#[proc_macro_attribute]
pub fn override_method(_attr: TokenStream, _item: TokenStream) -> TokenStream {
    marker_outside_parent_error("override_method")
}

/// Emits an Access Widener rule merged into `<mod_id>.accesswidener` and automatically remapped.
///
/// Example: `#[access_widener(accessible, class = "net.minecraft.world.entity.LivingEntity", method = "jumpFromGround", desc = "()V")]`.
#[proc_macro_attribute]
pub fn access_widener(attr: TokenStream, item: TokenStream) -> TokenStream {
    subclasses::expand_access_widener(attr, item)
}

/// Generates checked Rust bindings at compile time for any Java class in `.flr/sdk.flridx` (or `FLR_SDK_INDEX`).
///
/// ```rust,ignore
/// bind_class!("net.minecraft.SharedConstants" as McSharedConstants);
/// ```
#[proc_macro]
pub fn bind_class(input: TokenStream) -> TokenStream {
    bindgen::expand_bind_class(input)
}

/// Creates a `fabric_rs::api::Identifier` from `"namespace", "path"`, `"namespace:path"`, or vanilla `"path"`.
#[proc_macro]
pub fn id(input: TokenStream) -> TokenStream {
    bindgen::expand_id(input)
}
