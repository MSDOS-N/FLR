use fabric_rs_codegen::emit_rust_binding;
use fabric_rs_core::metadata::ModMetadataRecord;
use proc_macro::TokenStream;
use quote::quote;
use syn::parse::{Parse, ParseStream};
use syn::{Ident, LitStr, Token};

use crate::context::sdk_index;
use crate::section::emit_metadata_static;

struct BindClassInput {
    class_name: String,
    alias: Option<String>,
}

impl Parse for BindClassInput {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        let class_name = if input.peek(LitStr) {
            input.parse::<LitStr>()?.value()
        } else {
            // Allow unquoted Java path like `net.minecraft.world.level.Level`
            let mut parts = Vec::new();
            loop {
                let seg: Ident = input.parse()?;
                parts.push(seg.to_string());
                if input.peek(Token![.]) {
                    let _: Token![.] = input.parse()?;
                } else {
                    break;
                }
            }
            parts.join(".")
        };

        let alias = if input.peek(Token![as]) {
            let _: Token![as] = input.parse()?;
            Some(input.parse::<Ident>()?.to_string())
        } else {
            None
        };

        Ok(Self { class_name, alias })
    }
}

pub fn expand_bind_class(input: TokenStream) -> TokenStream {
    let parsed = match syn::parse::<BindClassInput>(input) {
        Ok(p) => p,
        Err(e) => return e.to_compile_error().into(),
    };

    let Some(idx) = sdk_index() else {
        let msg = format!(
            "FLR SDK index (.flridx) not found for bind_class!(\"{}\"). Run `cargo fabric sync` or `cargo fabric build` first.",
            parsed.class_name
        );
        return quote! { compile_error!(#msg); }.into();
    };

    let Some(entry) = idx.find_class(&parsed.class_name) else {
        let msg = format!(
            "Java class '{}' not found in SDK index for MC {} ({} classes indexed).",
            parsed.class_name,
            idx.mc_version,
            idx.classes.len()
        );
        return quote! { compile_error!(#msg); }.into();
    };

    let generated_src = emit_rust_binding(entry, parsed.alias.as_deref(), Some(idx));
    let generated_ts: proc_macro2::TokenStream = match generated_src.parse() {
        Ok(ts) => ts,
        Err(e) => {
            let msg = format!("Failed to parse emitted binding for {}: {e}", parsed.class_name);
            return quote! { compile_error!(#msg); }.into();
        }
    };

    let meta_static = emit_metadata_static(&ModMetadataRecord::JavaClassRef(entry.name.clone()));

    quote! {
        #generated_ts
        #meta_static
    }
    .into()
}

struct IdInput {
    ns: Option<String>,
    path: String,
}

impl Parse for IdInput {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        let first: LitStr = input.parse()?;
        if input.peek(Token![,]) {
            let _: Token![,] = input.parse()?;
            let second: LitStr = input.parse()?;
            Ok(Self {
                ns: Some(first.value()),
                path: second.value(),
            })
        } else {
            Ok(Self {
                ns: None,
                path: first.value(),
            })
        }
    }
}

pub fn expand_id(input: TokenStream) -> TokenStream {
    let parsed = match syn::parse::<IdInput>(input) {
        Ok(p) => p,
        Err(e) => return e.to_compile_error().into(),
    };

    if let Some(ns) = parsed.ns {
        let path = parsed.path;
        quote! { ::fabric_rs::api::Identifier::new(#ns, #path) }
    } else if let Some((ns, path)) = parsed.path.split_once(':') {
        quote! { ::fabric_rs::api::Identifier::new(#ns, #path) }
    } else {
        let path = parsed.path;
        quote! { ::fabric_rs::api::Identifier::vanilla(#path) }
    }
    .into()
}
