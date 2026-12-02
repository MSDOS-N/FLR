use fabric_rs_core::metadata::ModMetadataRecord;
use proc_macro2::{Span, TokenStream};
use quote::quote;

pub fn emit_metadata_static(record: &ModMetadataRecord) -> TokenStream {
    let bytes = record.encode_section_blob();
    let hash = record.deterministic_hash();
    let ident = syn::Ident::new(&format!("__FLR_META_{hash:016x}"), Span::call_site());
    let len = bytes.len();
    let lits = bytes
        .iter()
        .map(|b| syn::LitInt::new(&format!("0x{b:02x}u8"), Span::call_site()));

    quote! {
        const _: () = {
            #[cfg_attr(any(target_os = "linux", target_os = "android", target_os = "freebsd"), unsafe(link_section = ".flr_meta"))]
            #[cfg_attr(target_os = "windows", unsafe(link_section = ".flrmeta"))]
            #[cfg_attr(target_os = "macos", unsafe(link_section = "__DATA,__flr_meta"))]
            #[used]
            #[doc(hidden)]
            static #ident: [u8; #len] = [ #(#lits),* ];
        };
    }
}
