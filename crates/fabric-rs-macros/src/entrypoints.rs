use fabric_rs_core::metadata::{jni_symbol_name, EntrypointMeta, ModMetadataRecord};
use proc_macro::TokenStream;
use quote::{format_ident, quote};
use syn::{parse_macro_input, ItemFn, ReturnType};

use crate::context::project_context;
use crate::section::emit_metadata_static;

pub fn expand_entrypoint(entry_type: &str, _attr: TokenStream, item: TokenStream) -> TokenStream {
    let func = parse_macro_input!(item as ItemFn);
    let fn_ident = &func.sig.ident;
    let fn_name_str = fn_ident.to_string();

    let ctx = project_context();
    let bootstrap_internal = format!("dev/fabricrs/mod_{}/RustBootstrap", ctx.clean_id);
    let jni_method_tail = format!("native_{entry_type}_{fn_name_str}");
    let jni_sym = jni_symbol_name(&bootstrap_internal, &jni_method_tail);
    let jni_ident = format_ident!("{}", jni_sym);

    let meta_record = ModMetadataRecord::Entrypoint(EntrypointMeta {
        entry_type: entry_type.to_string(),
        jni_symbol: jni_sym,
        rust_fn: jni_method_tail,
    });
    let meta_static = emit_metadata_static(&meta_record);
    let sdk_meta_record = ModMetadataRecord::SdkMeta {
        protocol_version: fabric_rs_core::FLR_PROTOCOL_VERSION,
        sdk_version: env!("CARGO_PKG_VERSION").to_string(),
    };
    let sdk_meta_static = emit_metadata_static(&sdk_meta_record);

    let returns_result = !matches!(func.sig.output, ReturnType::Default);

    let call_expr = if returns_result {
        quote! { #fn_ident(&mut ctx)?; }
    } else {
        quote! { #fn_ident(&mut ctx); }
    };

    let expanded = quote! {
        #func

        #meta_static
        #sdk_meta_static

        #[unsafe(no_mangle)]
        #[allow(non_snake_case, clippy::not_unsafe_ptr_arg_deref)]
        pub extern "system" fn #jni_ident(
            mut env: ::fabric_rs::jni::JNIEnv,
            _class: ::fabric_rs::jni::objects::JClass,
        ) {
            ::fabric_rs::runtime::init_mod_runtime(&mut env, #bootstrap_internal);
            ::fabric_rs::panic_guard::catch_and_throw_unit(&mut env, |env| {
                let mut ctx = ::fabric_rs::JvmContext::from_env_ref(env);
                #call_expr
                Ok::<(), ::fabric_rs::FabricError>(())
            });
        }
    };

    expanded.into()
}
