use fabric_rs_core::metadata::{
    jni_symbol_name, MixinMeta, MixinMethodKind, MixinMethodMeta, ModMetadataRecord,
};
use proc_macro::TokenStream;
use quote::{format_ident, quote};
use syn::{parse_macro_input, Item, ItemMod};

use crate::context::project_context;
use crate::section::emit_metadata_static;
use crate::validate::{
    active_validation_index, build_this_binding, build_typed_args_extraction,
    classify_return_style, is_jobject_slice_arg, is_ref_type, validate_class_ref,
    validate_field_ref, validate_method_ref, wrap_return_to_jobject,
};

fn to_pascal_case(s: &str) -> String {
    s.split('_')
        .filter(|p| !p.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                None => String::new(),
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
            }
        })
        .collect()
}

pub fn expand_mixin(attr: TokenStream, item: TokenStream) -> TokenStream {
    let mut target_class = String::new();
    let mut priority: i32 = 1000;
    let mut side = "common".to_string();
    let mut remap = true;
    let mut validate_enabled = true;

    let parser = syn::meta::parser(|meta| {
        if meta.path.is_ident("target") {
            target_class = meta.value()?.parse::<syn::LitStr>()?.value();
            Ok(())
        } else if meta.path.is_ident("priority") {
            priority = meta.value()?.parse::<syn::LitInt>()?.base10_parse()?;
            Ok(())
        } else if meta.path.is_ident("side") {
            side = meta.value()?.parse::<syn::LitStr>()?.value();
            Ok(())
        } else if meta.path.is_ident("remap") {
            remap = meta.value()?.parse::<syn::LitBool>()?.value();
            Ok(())
        } else if meta.path.is_ident("validate") {
            validate_enabled = meta.value()?.parse::<syn::LitBool>()?.value();
            Ok(())
        } else {
            Err(meta.error("Unsupported #[mixin] attribute key"))
        }
    });
    parse_macro_input!(attr with parser);

    if target_class.is_empty() {
        return syn::Error::new(
            proc_macro2::Span::call_site(),
            "#[mixin(target = \"...\")] requires `target`",
        )
        .to_compile_error()
        .into();
    }

    let val_idx = if validate_enabled {
        active_validation_index()
    } else {
        None
    };

    if let Some(idx) = val_idx
        && let Err(err) = validate_class_ref(
            idx,
            &target_class,
            proc_macro2::Span::call_site(),
            "#[mixin(target = ...)]",
        ) {
            return err.to_compile_error().into();
        }

    let mut module = parse_macro_input!(item as ItemMod);
    let mod_name_str = module.ident.to_string();
    let ctx = project_context();
    let clean_id = &ctx.clean_id;
    let mixin_short = format!("Mixin{}", to_pascal_case(&mod_name_str));
    let mixin_class = format!("dev.fabricrs.mod_{clean_id}.mixins.{mixin_short}");
    let tramp_internal = format!("dev/fabricrs/mod_{clean_id}/MixinTrampolines");

    let mut methods_meta: Vec<MixinMethodMeta> = Vec::new();
    let mut generated_trampolines = Vec::new();

    if let Some((_, ref mut items)) = module.content {
        for item in items.iter_mut() {
            let Item::Fn(func) = item else {
                continue;
            };

            let mut kind: Option<MixinMethodKind> = None;
            let mut target_method = String::new();
            let mut target_desc = String::new();
            let mut at = "HEAD".to_string();
            let mut at_value: Option<String> = None;
            let mut cancellable = false;
            let mut field_name: Option<String> = None;
            let mut arg_index: Option<i32> = None;
            let mut ordinal: Option<i32> = None;
            let mut hook_optional = false;
            let mut hook_validate = true;

            let mut retained_attrs = Vec::new();
            for attr in func.attrs.drain(..) {
                let Some(attr_name) = attr.path().get_ident().map(|i| i.to_string()) else {
                    retained_attrs.push(attr);
                    continue;
                };
                let parsed_kind = match attr_name.as_str() {
                    "inject" => Some(MixinMethodKind::Inject),
                    "redirect" => Some(MixinMethodKind::Redirect),
                    "modify_arg" => Some(MixinMethodKind::ModifyArg),
                    "modify_variable" => Some(MixinMethodKind::ModifyVariable),
                    "modify_return_value" => Some(MixinMethodKind::ModifyReturnValue),
                    "wrap_operation" => Some(MixinMethodKind::WrapOperation),
                    "accessor" => Some(MixinMethodKind::Accessor),
                    "invoker" => Some(MixinMethodKind::Invoker),
                    _ => None,
                };
                let Some(k) = parsed_kind else {
                    retained_attrs.push(attr);
                    continue;
                };
                kind = Some(k);

                if let syn::Meta::List(list) = &attr.meta {
                    let _ = list.parse_nested_meta(|nested| {
                        if nested.path.is_ident("method") {
                            target_method = nested.value()?.parse::<syn::LitStr>()?.value();
                        } else if nested.path.is_ident("desc") {
                            target_desc = nested.value()?.parse::<syn::LitStr>()?.value();
                        } else if nested.path.is_ident("at") {
                            at = nested.value()?.parse::<syn::LitStr>()?.value();
                        } else if nested.path.is_ident("at_value") || nested.path.is_ident("target") {
                            at_value = Some(nested.value()?.parse::<syn::LitStr>()?.value());
                        } else if nested.path.is_ident("cancellable") {
                            cancellable = nested.value()?.parse::<syn::LitBool>()?.value();
                        } else if nested.path.is_ident("field") {
                            field_name = Some(nested.value()?.parse::<syn::LitStr>()?.value());
                        } else if nested.path.is_ident("index") {
                            arg_index = Some(nested.value()?.parse::<syn::LitInt>()?.base10_parse()?);
                        } else if nested.path.is_ident("ordinal") {
                            ordinal = Some(nested.value()?.parse::<syn::LitInt>()?.base10_parse()?);
                        } else if nested.path.is_ident("optional") {
                            hook_optional = nested.value()?.parse::<syn::LitBool>()?.value();
                        } else if nested.path.is_ident("validate") {
                            hook_validate = nested.value()?.parse::<syn::LitBool>()?.value();
                        }
                        Ok(())
                    });
                }
            }
            func.attrs = retained_attrs;

            let Some(k) = kind else {
                continue;
            };

            if let Some(idx) = val_idx
                && hook_validate && !hook_optional {
                    let span = func.sig.ident.span();
                    match k {
                        MixinMethodKind::Accessor => {
                            if let Some(ref f_name) = field_name
                                && let Err(err) = validate_field_ref(
                                    idx,
                                    &target_class,
                                    f_name,
                                    span,
                                    "#[accessor]",
                                ) {
                                    return err.to_compile_error().into();
                                }
                        }
                        _ => {
                            if !target_method.is_empty()
                                && let Err(err) = validate_method_ref(
                                    idx,
                                    std::slice::from_ref(&target_class),
                                    &target_method,
                                    Some(&target_desc),
                                    span,
                                    "#[mixin] hook",
                                ) {
                                    return err.to_compile_error().into();
                                }
                        }
                    }
                }

            let fn_ident = &func.sig.ident;
            let fn_name = format!("{mod_name_str}_{}", fn_ident);
            let jni_sym = jni_symbol_name(&tramp_internal, &fn_name);
            let jni_ident = format_ident!("{}", jni_sym);
            let ret_style = classify_return_style(&func.sig.output);
            let inputs: Vec<&syn::FnArg> = func.sig.inputs.iter().collect();
            let arg_count = inputs.len();

            methods_meta.push(MixinMethodMeta {
                kind: k,
                rust_fn_name: fn_name.clone(),
                target_method: target_method.clone(),
                target_desc: target_desc.clone(),
                at,
                at_value,
                cancellable,
                jni_symbol: jni_sym.clone(),
                field_name,
                arg_index,
                ordinal,
            });

            match k {
                MixinMethodKind::Inject => {
                    let (this_stmt, this_expr) = match build_this_binding(inputs.get(1).copied()) {
                        Ok(b) => b,
                        Err(e) => return e.to_compile_error().into(),
                    };
                    let cb_is_ref = inputs
                        .get(2)
                        .and_then(|a| match a {
                            syn::FnArg::Typed(pt) => Some(is_ref_type(&pt.ty)),
                            _ => None,
                        })
                        .unwrap_or(false);
                    let cb_expr = if cb_is_ref {
                        quote! { &cb }
                    } else {
                        quote! { cb }
                    };
                    let legacy_slice = arg_count == 4
                        && matches!(inputs.get(3), Some(syn::FnArg::Typed(pt)) if is_jobject_slice_arg(&pt.ty));
                    let body_call = if legacy_slice {
                        let raw_call = quote! { #fn_ident(&mut ctx, #this_expr, #cb_expr, &args_vec) };
                        let ret_wrapped = wrap_return_to_jobject(ret_style, raw_call);
                        quote! {
                            #this_stmt
                            #ret_wrapped
                        }
                    } else {
                        let (arg_stmts, call_exprs) = match build_typed_args_extraction(
                            &func.sig,
                            3,
                            &target_desc,
                            true,
                        ) {
                            Ok(v) => v,
                            Err(e) => return e.to_compile_error().into(),
                        };
                        let raw_call =
                            quote! { #fn_ident(&mut ctx, #this_expr, #cb_expr, #(#call_exprs),*) };
                        let ret_wrapped = wrap_return_to_jobject(ret_style, raw_call);
                        quote! {
                            #this_stmt
                            #(#arg_stmts)*
                            #ret_wrapped
                        }
                    };
                    generated_trampolines.push(quote! {
                        #[unsafe(no_mangle)]
                        #[allow(non_snake_case, clippy::not_unsafe_ptr_arg_deref)]
                        pub extern "system" fn #jni_ident(
                            mut env: ::fabric_rs::jni::JNIEnv,
                            _class: ::fabric_rs::jni::objects::JClass,
                            this_raw: ::fabric_rs::jni::sys::jobject,
                            ci_raw: ::fabric_rs::jni::sys::jobject,
                            args_raw: ::fabric_rs::jni::sys::jobjectArray,
                        ) {
                            ::fabric_rs::panic_guard::catch_and_throw_unit(&mut env, |env| {
                                let ci_obj = unsafe { ::fabric_rs::jni::objects::JObject::from_raw(ci_raw) };
                                let cb = ::fabric_rs::mixin::CallbackInfo::from_raw(ci_obj);
                                let args_vec = ::fabric_rs::events::extract_jobject_array(env, args_raw)?;
                                let mut ctx = ::fabric_rs::JvmContext::from_env_ref(env);
                                let _ignored = (|| -> Result<::fabric_rs::jni::objects::JObject, ::fabric_rs::FabricError> {
                                    #body_call
                                })()?;
                                Ok::<(), ::fabric_rs::FabricError>(())
                            });
                        }
                    });
                }
                MixinMethodKind::Redirect | MixinMethodKind::WrapOperation => {
                    let (this_stmt, this_expr) = match build_this_binding(inputs.get(1).copied()) {
                        Ok(b) => b,
                        Err(e) => return e.to_compile_error().into(),
                    };
                    let legacy_slice = arg_count == 3
                        && matches!(inputs.get(2), Some(syn::FnArg::Typed(pt)) if is_jobject_slice_arg(&pt.ty));
                    let body_call = if legacy_slice {
                        let raw_call = quote! { #fn_ident(&mut ctx, #this_expr, &args_vec) };
                        let ret_wrapped = wrap_return_to_jobject(ret_style, raw_call);
                        quote! {
                            #this_stmt
                            #ret_wrapped
                        }
                    } else {
                        let (arg_stmts, call_exprs) = match build_typed_args_extraction(
                            &func.sig,
                            2,
                            &target_desc,
                            false,
                        ) {
                            Ok(v) => v,
                            Err(e) => return e.to_compile_error().into(),
                        };
                        let raw_call = quote! { #fn_ident(&mut ctx, #this_expr, #(#call_exprs),*) };
                        let ret_wrapped = wrap_return_to_jobject(ret_style, raw_call);
                        quote! {
                            #this_stmt
                            #(#arg_stmts)*
                            #ret_wrapped
                        }
                    };
                    generated_trampolines.push(quote! {
                        #[unsafe(no_mangle)]
                        #[allow(non_snake_case, clippy::not_unsafe_ptr_arg_deref)]
                        pub extern "system" fn #jni_ident(
                            mut env: ::fabric_rs::jni::JNIEnv,
                            _class: ::fabric_rs::jni::objects::JClass,
                            this_raw: ::fabric_rs::jni::sys::jobject,
                            args_raw: ::fabric_rs::jni::sys::jobjectArray,
                        ) -> ::fabric_rs::jni::sys::jobject {
                            ::fabric_rs::panic_guard::catch_and_throw_obj(&mut env, |env| {
                                let args_vec = ::fabric_rs::events::extract_jobject_array(env, args_raw)?;
                                let mut ctx = ::fabric_rs::JvmContext::from_env_ref(env);
                                #body_call
                            })
                        }
                    });
                }
                MixinMethodKind::ModifyArg
                | MixinMethodKind::ModifyVariable
                | MixinMethodKind::ModifyReturnValue => {
                    let (this_stmt, this_expr) = match build_this_binding(inputs.get(1).copied()) {
                        Ok(b) => b,
                        Err(e) => return e.to_compile_error().into(),
                    };
                    let (arg_stmts, call_exprs) = match build_typed_args_extraction(
                        &func.sig,
                        2,
                        "",
                        false,
                    ) {
                        Ok(v) => v,
                        Err(e) => return e.to_compile_error().into(),
                    };
                    let raw_call = quote! { #fn_ident(&mut ctx, #this_expr, #(#call_exprs),*) };
                    let ret_wrapped = wrap_return_to_jobject(ret_style, raw_call);
                    generated_trampolines.push(quote! {
                        #[unsafe(no_mangle)]
                        #[allow(non_snake_case, clippy::not_unsafe_ptr_arg_deref)]
                        pub extern "system" fn #jni_ident(
                            mut env: ::fabric_rs::jni::JNIEnv,
                            _class: ::fabric_rs::jni::objects::JClass,
                            this_raw: ::fabric_rs::jni::sys::jobject,
                            val_raw: ::fabric_rs::jni::sys::jobject,
                        ) -> ::fabric_rs::jni::sys::jobject {
                            ::fabric_rs::panic_guard::catch_and_throw_obj(&mut env, |env| {
                                let args_vec = [unsafe { ::fabric_rs::jni::objects::JObject::from_raw(val_raw) }];
                                let mut ctx = ::fabric_rs::JvmContext::from_env_ref(env);
                                #this_stmt
                                #(#arg_stmts)*
                                #ret_wrapped
                            })
                        }
                    });
                }
                MixinMethodKind::Accessor | MixinMethodKind::Invoker => {}
            }
        }

        for t in generated_trampolines {
            let parsed_item: Item = syn::parse2(t).expect("valid trampoline fn");
            items.push(parsed_item);
        }
    }

    let meta_record = ModMetadataRecord::Mixin(MixinMeta {
        mixin_class,
        target_class: target_class.replace('.', "/"),
        priority,
        side,
        remap,
        methods: methods_meta,
    });
    let meta_static = emit_metadata_static(&meta_record);

    let expanded = quote! {
        #module
        #meta_static
    };
    expanded.into()
}
