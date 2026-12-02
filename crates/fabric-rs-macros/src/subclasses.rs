use fabric_rs_core::metadata::{
    jni_symbol_name, AccessWidenerRule, ModMetadataRecord, SubclassConstructorMeta, SubclassMeta,
    SubclassMethodMeta, SubclassSuperCallMeta,
};
use proc_macro::TokenStream;
use quote::{format_ident, quote};
use syn::{parse_macro_input, Item, ItemMod};

use crate::context::project_context;
use crate::section::emit_metadata_static;
use crate::validate::{
    active_validation_index, build_this_binding, build_typed_args_extraction,
    classify_return_style, is_i64_type, is_jobject_slice_arg, validate_class_ref,
    validate_constructor_ref, validate_field_ref, validate_method_ref, wrap_return_to_jobject,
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

pub fn expand_subclass(attr: TokenStream, item: TokenStream) -> TokenStream {
    let mut extends = String::new();
    let mut class_name: Option<String> = None;
    let mut interfaces: Vec<String> = Vec::new();
    let mut constructors: Vec<String> = Vec::new();
    let mut super_specs: Vec<String> = Vec::new();
    let mut has_handle = true;
    let mut validate_enabled = true;
    let mut class_signature: Option<String> = None;

    let parser = syn::meta::parser(|meta| {
        if meta.path.is_ident("extends") {
            extends = meta.value()?.parse::<syn::LitStr>()?.value();
            Ok(())
        } else if meta.path.is_ident("name") {
            class_name = Some(meta.value()?.parse::<syn::LitStr>()?.value());
            Ok(())
        } else if meta.path.is_ident("has_handle") {
            has_handle = meta.value()?.parse::<syn::LitBool>()?.value();
            Ok(())
        } else if meta.path.is_ident("validate") {
            validate_enabled = meta.value()?.parse::<syn::LitBool>()?.value();
            Ok(())
        } else if meta.path.is_ident("signature") {
            class_signature = Some(meta.value()?.parse::<syn::LitStr>()?.value());
            Ok(())
        } else if meta.path.is_ident("interfaces") {
            let value = meta.value()?;
            let content;
            syn::bracketed!(content in value);
            while !content.is_empty() {
                let s: syn::LitStr = content.parse()?;
                interfaces.push(s.value());
                if content.peek(syn::Token![,]) {
                    let _: syn::Token![,] = content.parse()?;
                }
            }
            Ok(())
        } else if meta.path.is_ident("constructors") {
            let value = meta.value()?;
            let content;
            syn::bracketed!(content in value);
            while !content.is_empty() {
                let s: syn::LitStr = content.parse()?;
                constructors.push(s.value());
                if content.peek(syn::Token![,]) {
                    let _: syn::Token![,] = content.parse()?;
                }
            }
            Ok(())
        } else if meta.path.is_ident("super_methods") {
            let value = meta.value()?;
            let content;
            syn::bracketed!(content in value);
            while !content.is_empty() {
                let s: syn::LitStr = content.parse()?;
                super_specs.push(s.value());
                if content.peek(syn::Token![,]) {
                    let _: syn::Token![,] = content.parse()?;
                }
            }
            Ok(())
        } else {
            Err(meta.error("Unsupported #[subclass] attribute"))
        }
    });
    parse_macro_input!(attr with parser);

    if extends.is_empty() {
        return syn::Error::new(
            proc_macro2::Span::call_site(),
            "#[subclass(extends = \"...\")] requires `extends`",
        )
        .to_compile_error()
        .into();
    }

    let val_idx = if validate_enabled {
        active_validation_index()
    } else {
        None
    };

    let mut owner_hierarchy = vec![extends.clone()];
    owner_hierarchy.extend(interfaces.iter().cloned());

    if let Some(idx) = val_idx {
        if let Err(err) = validate_class_ref(
            idx,
            &extends,
            proc_macro2::Span::call_site(),
            "#[subclass(extends = ...)]",
        ) {
            return err.to_compile_error().into();
        }
        for iface in &interfaces {
            if let Err(err) = validate_class_ref(
                idx,
                iface,
                proc_macro2::Span::call_site(),
                "#[subclass(interfaces)]",
            ) {
                return err.to_compile_error().into();
            }
        }
        for ctor in &constructors {
            if let Err(err) = validate_constructor_ref(
                idx,
                &extends,
                ctor,
                proc_macro2::Span::call_site(),
            ) {
                return err.to_compile_error().into();
            }
        }
    }

    let mut module = parse_macro_input!(item as ItemMod);
    let mod_name_str = module.ident.to_string();
    let ctx = project_context();
    let clean_id = &ctx.clean_id;
    let short_name = class_name.unwrap_or_else(|| to_pascal_case(&mod_name_str));
    let java_class_internal = if short_name.contains('/') || short_name.contains('.') {
        short_name.replace('.', "/")
    } else {
        format!("dev/fabricrs/mod_{clean_id}/sub/{short_name}")
    };
    let tramp_internal = format!("dev/fabricrs/mod_{clean_id}/SubclassTrampolines");

    let mut methods_meta = Vec::new();
    let mut super_calls_meta = Vec::new();
    let mut super_helper_fns: Vec<proc_macro2::TokenStream> = Vec::new();
    let mut trampolines = Vec::new();

    for spec in &super_specs {
        let Some((lhs, desc)) = spec.split_once(':') else {
            return syn::Error::new(
                proc_macro2::Span::call_site(),
                format!("super_methods entry `{spec}` must use `name:(desc)ret` or `alias=name:(desc)ret`"),
            )
            .to_compile_error()
            .into();
        };
        let (alias, m_name) = if let Some((a, n)) = lhs.split_once('=') {
            (a.trim().to_string(), n.trim().to_string())
        } else {
            (lhs.trim().to_string(), lhs.trim().to_string())
        };
        let bridge_name = format!("flrSuper_{alias}");
        let fn_ident = format_ident!("super_{}", alias);
        let desc_owned = desc.trim().to_string();
        if let Some(idx) = val_idx
            && let Err(err) = validate_method_ref(
                idx,
                &owner_hierarchy,
                &m_name,
                Some(&desc_owned),
                proc_macro2::Span::call_site(),
                "#[subclass(super_methods)]",
            ) {
                return err.to_compile_error().into();
            }
        super_calls_meta.push(SubclassSuperCallMeta {
            bridge_name: bridge_name.clone(),
            method_name: m_name,
            descriptor: desc_owned.clone(),
        });
        super_helper_fns.push(quote! {
            pub fn #fn_ident<'local>(
                ctx: &mut ::fabric_rs::JvmContext<'local>,
                this_obj: &::fabric_rs::jni::objects::JObject<'local>,
                args: &[::fabric_rs::jni::objects::JValue],
            ) -> Result<::fabric_rs::jni::objects::JValueOwned<'local>, ::fabric_rs::FabricError> {
                let mapped_desc = ::fabric_rs::mappings::remap_descriptor(&mut ctx.env, #desc_owned);
                Ok(ctx.env.call_method(this_obj, #bridge_name, &mapped_desc, args)?)
            }
        });
    }

    if let Some((_, ref mut items)) = module.content {
        for item in items.iter_mut() {
            let Item::Fn(func) = item else {
                continue;
            };
            let mut override_name: Option<String> = None;
            let mut override_desc: Option<String> = None;
            let mut is_static = false;
            let mut super_call = false;
            let mut hook_optional = false;
            let mut hook_validate = true;
            let mut method_signature: Option<String> = None;

            let mut retained = Vec::new();
            for attr in func.attrs.drain(..) {
                if attr.path().is_ident("override_method") {
                    if let syn::Meta::List(list) = &attr.meta {
                        let _ = list.parse_nested_meta(|nested| {
                            if nested.path.is_ident("name") {
                                override_name = Some(nested.value()?.parse::<syn::LitStr>()?.value());
                            } else if nested.path.is_ident("desc") {
                                override_desc = Some(nested.value()?.parse::<syn::LitStr>()?.value());
                            } else if nested.path.is_ident("static_method") {
                                is_static = nested.value()?.parse::<syn::LitBool>()?.value();
                            } else if nested.path.is_ident("super_call") || nested.path.is_ident("call_super") {
                                super_call = nested.value()?.parse::<syn::LitBool>()?.value();
                            } else if nested.path.is_ident("optional") {
                                hook_optional = nested.value()?.parse::<syn::LitBool>()?.value();
                            } else if nested.path.is_ident("validate") {
                                hook_validate = nested.value()?.parse::<syn::LitBool>()?.value();
                            } else if nested.path.is_ident("signature") {
                                method_signature = Some(nested.value()?.parse::<syn::LitStr>()?.value());
                            }
                            Ok(())
                        });
                    }
                } else {
                    retained.push(attr);
                }
            }
            func.attrs = retained;

            let Some(m_name) = override_name else {
                continue;
            };
            let m_desc = override_desc.unwrap_or_else(|| "()V".to_string());
            if let Some(idx) = val_idx
                && hook_validate && !hook_optional
                    && let Err(err) = validate_method_ref(
                        idx,
                        &owner_hierarchy,
                        &m_name,
                        Some(&m_desc),
                        func.sig.ident.span(),
                        "#[override_method]",
                    ) {
                        return err.to_compile_error().into();
                    }
            let fn_ident = &func.sig.ident;
            let tramp_fn = format!("{mod_name_str}_{}", fn_ident);
            let jni_sym = jni_symbol_name(&tramp_internal, &tramp_fn);
            let jni_ident = format_ident!("{}", jni_sym);
            let ret_style = classify_return_style(&func.sig.output);
            let inputs: Vec<&syn::FnArg> = func.sig.inputs.iter().collect();
            let arg_count = inputs.len();

            if super_call && !is_static {
                let bridge_name = format!("flrSuper_{fn_ident}");
                let super_fn_ident = format_ident!("super_{fn_ident}");
                let desc_owned = m_desc.clone();
                super_calls_meta.push(SubclassSuperCallMeta {
                    bridge_name: bridge_name.clone(),
                    method_name: m_name.clone(),
                    descriptor: desc_owned.clone(),
                });
                super_helper_fns.push(quote! {
                    pub fn #super_fn_ident<'local>(
                        ctx: &mut ::fabric_rs::JvmContext<'local>,
                        this_obj: &::fabric_rs::jni::objects::JObject<'local>,
                        args: &[::fabric_rs::jni::objects::JValue],
                    ) -> Result<::fabric_rs::jni::objects::JValueOwned<'local>, ::fabric_rs::FabricError> {
                        let mapped_desc = ::fabric_rs::mappings::remap_descriptor(&mut ctx.env, #desc_owned);
                        Ok(ctx.env.call_method(this_obj, #bridge_name, &mapped_desc, args)?)
                    }
                });
            }

            methods_meta.push(SubclassMethodMeta {
                method_name: m_name,
                descriptor: m_desc.clone(),
                jni_symbol: format!("trampoline:{tramp_fn}"),
                is_static,
                pass_super_handle: super_call,
                signature: method_signature,
            });

            let has_handle_param = arg_count >= 3
                && matches!(inputs.get(1), Some(syn::FnArg::Typed(pt)) if is_i64_type(&pt.ty));
            let fixed_prefix = if has_handle_param { 3 } else { 2 };
            let this_idx = if has_handle_param { 2 } else { 1 };
            let (this_stmt, this_expr) = match build_this_binding(inputs.get(this_idx).copied()) {
                Ok(b) => b,
                Err(e) => return e.to_compile_error().into(),
            };
            let is_legacy_slice = arg_count == fixed_prefix + 1
                && matches!(
                    inputs.get(fixed_prefix),
                    Some(syn::FnArg::Typed(pt)) if is_jobject_slice_arg(&pt.ty)
                );

            let body_call = if is_legacy_slice {
                let raw_call = if has_handle_param {
                    quote! { #fn_ident(&mut ctx, handle, #this_expr, &args_vec) }
                } else {
                    quote! { #fn_ident(&mut ctx, #this_expr, &args_vec) }
                };
                let ret_wrapped = wrap_return_to_jobject(ret_style, raw_call);
                quote! {
                    #this_stmt
                    #ret_wrapped
                }
            } else {
                let (arg_stmts, call_exprs) = match build_typed_args_extraction(
                    &func.sig,
                    fixed_prefix,
                    &m_desc,
                    false,
                ) {
                    Ok(v) => v,
                    Err(e) => return e.to_compile_error().into(),
                };
                let raw_call = if has_handle_param {
                    quote! { #fn_ident(&mut ctx, handle, #this_expr, #(#call_exprs),*) }
                } else {
                    quote! { #fn_ident(&mut ctx, #this_expr, #(#call_exprs),*) }
                };
                let ret_wrapped = wrap_return_to_jobject(ret_style, raw_call);
                quote! {
                    #this_stmt
                    #(#arg_stmts)*
                    #ret_wrapped
                }
            };

            trampolines.push(quote! {
                #[unsafe(no_mangle)]
                #[allow(non_snake_case, clippy::not_unsafe_ptr_arg_deref)]
                pub extern "system" fn #jni_ident(
                    mut env: ::fabric_rs::jni::JNIEnv,
                    _class: ::fabric_rs::jni::objects::JClass,
                    handle: ::fabric_rs::jni::sys::jlong,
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

        let helpers: Vec<Item> = syn::parse2::<syn::File>(quote! {
            pub const JAVA_CLASS: &'static str = #java_class_internal;

            pub fn new_instance<'local>(
                ctx: &mut ::fabric_rs::JvmContext<'local>,
                ctor_desc: &str,
                args: &[::fabric_rs::jni::objects::JValue],
            ) -> Result<::fabric_rs::jni::objects::JObject<'local>, ::fabric_rs::FabricError> {
                let mapped_desc = ::fabric_rs::mappings::remap_descriptor(&mut ctx.env, ctor_desc);
                let cls = ctx.find_class(JAVA_CLASS)?;
                let obj = ctx.env.new_object(cls, &mapped_desc, args)?;
                Ok(obj)
            }

            pub fn new_with_handle<'local, T: Send + Sync + 'static>(
                ctx: &mut ::fabric_rs::JvmContext<'local>,
                ctor_desc_without_handle: &str,
                args: &[::fabric_rs::jni::objects::JValue],
                state: T,
            ) -> Result<::fabric_rs::jni::objects::JObject<'local>, ::fabric_rs::FabricError> {
                let handle = ::std::sync::Arc::into_raw(::std::sync::Arc::new(state)) as i64;
                let full_desc = ctor_desc_without_handle.replace(")V", "J)V");
                let mapped_desc = ::fabric_rs::mappings::remap_descriptor(&mut ctx.env, &full_desc);
                let mut full_args = args.to_vec();
                full_args.push(::fabric_rs::jni::objects::JValue::Long(handle));
                let cls = ctx.find_class(JAVA_CLASS)?;
                let obj = ctx.env.new_object(cls, &mapped_desc, &full_args)?;
                Ok(obj)
            }

            pub fn get_handle(
                ctx: &mut ::fabric_rs::JvmContext<'_>,
                obj: &::fabric_rs::jni::objects::JObject<'_>,
            ) -> Result<i64, ::fabric_rs::FabricError> {
                Ok(ctx.env.get_field(obj, "flrHandle", "J")?.j()?)
            }

            /// Borrows the Rust state attached to this Java instance's `flrHandle`.
            pub fn borrow_state<T: Send + Sync + 'static>(handle: i64) -> Option<&'static T> {
                if handle == 0 {
                    return None;
                }
                unsafe { Some(&*(handle as *const T)) }
            }

            /// Clones an `Arc<T>` reference to the state attached to `flrHandle`.
            pub fn clone_state<T: Send + Sync + 'static>(handle: i64) -> Option<::std::sync::Arc<T>> {
                if handle == 0 {
                    return None;
                }
                let ptr = handle as *const T;
                unsafe {
                    ::std::sync::Arc::increment_strong_count(ptr);
                    Some(::std::sync::Arc::from_raw(ptr))
                }
            }

            /// Safely reads `flrHandle` from a Java object if it is an instance of `JAVA_CLASS`.
            pub fn borrow_obj<T: Send + Sync + 'static>(
                ctx: &mut ::fabric_rs::JvmContext<'_>,
                obj: &::fabric_rs::jni::objects::JObject<'_>,
            ) -> Option<::std::sync::Arc<T>> {
                if obj.is_null() {
                    return None;
                }
                let cls = ctx.find_class(JAVA_CLASS).ok()?;
                if !ctx.env.is_instance_of(obj, cls).unwrap_or(false) {
                    return None;
                }
                let handle = get_handle(ctx, obj).ok()?;
                clone_state(handle)
            }

            /// Clears `flrHandle` on the Java object and takes ownership of its original `Arc<T>`.
            pub fn take_handle<T: Send + Sync + 'static>(
                ctx: &mut ::fabric_rs::JvmContext<'_>,
                obj: &::fabric_rs::jni::objects::JObject<'_>,
            ) -> Option<::std::sync::Arc<T>> {
                let handle = get_handle(ctx, obj).ok()?;
                if handle == 0 {
                    return None;
                }
                let _ = ctx.env.set_field(
                    obj,
                    "flrHandle",
                    "J",
                    ::fabric_rs::jni::objects::JValue::Long(0),
                );
                unsafe { Some(::std::sync::Arc::from_raw(handle as *const T)) }
            }

            #(#super_helper_fns)*
        })
        .expect("valid subclass helper items")
        .items;

        items.extend(helpers);
        for t in trampolines {
            items.push(syn::parse2(t).expect("valid subclass trampoline"));
        }
    }

    let ctors_meta = if constructors.is_empty() {
        vec![SubclassConstructorMeta {
            descriptor: "()V".to_string(),
        }]
    } else {
        constructors
            .into_iter()
            .map(|d| SubclassConstructorMeta { descriptor: d })
            .collect()
    };

    let meta_record = ModMetadataRecord::Subclass(SubclassMeta {
        java_class_name: java_class_internal,
        super_class: extends.replace('.', "/"),
        interfaces: interfaces.into_iter().map(|i| i.replace('.', "/")).collect(),
        constructors: ctors_meta,
        methods: methods_meta,
        super_calls: super_calls_meta,
        has_rust_handle: has_handle,
        signature: class_signature,
    });
    let meta_static = emit_metadata_static(&meta_record);

    let expanded = quote! {
        #module
        #meta_static
    };
    expanded.into()
}

pub fn expand_access_widener(attr: TokenStream, item: TokenStream) -> TokenStream {
    let mut access = "accessible".to_string();
    let mut target_kind = "class".to_string();
    let mut owner = String::new();
    let mut name: Option<String> = None;
    let mut descriptor: Option<String> = None;
    let mut validate_enabled = true;

    let parser = syn::meta::parser(|meta| {
        if meta.path.is_ident("accessible") {
            access = "accessible".to_string();
            Ok(())
        } else if meta.path.is_ident("extendable") {
            access = "extendable".to_string();
            Ok(())
        } else if meta.path.is_ident("mutable") {
            access = "mutable".to_string();
            Ok(())
        } else if meta.path.is_ident("class") {
            owner = meta.value()?.parse::<syn::LitStr>()?.value().replace('.', "/");
            target_kind = "class".to_string();
            Ok(())
        } else if meta.path.is_ident("method") {
            name = Some(meta.value()?.parse::<syn::LitStr>()?.value());
            target_kind = "method".to_string();
            Ok(())
        } else if meta.path.is_ident("field") {
            name = Some(meta.value()?.parse::<syn::LitStr>()?.value());
            target_kind = "field".to_string();
            Ok(())
        } else if meta.path.is_ident("desc") {
            descriptor = Some(meta.value()?.parse::<syn::LitStr>()?.value());
            Ok(())
        } else if meta.path.is_ident("validate") {
            validate_enabled = meta.value()?.parse::<syn::LitBool>()?.value();
            Ok(())
        } else {
            Err(meta.error("Unsupported #[access_widener] option"))
        }
    });
    parse_macro_input!(attr with parser);

    if validate_enabled && !owner.is_empty()
        && let Some(idx) = active_validation_index() {
            if let Err(err) = validate_class_ref(
                idx,
                &owner,
                proc_macro2::Span::call_site(),
                "#[access_widener]",
            ) {
                return err.to_compile_error().into();
            }
            if target_kind == "method" {
                if let Some(ref m_name) = name
                    && let Err(err) = validate_method_ref(
                        idx,
                        std::slice::from_ref(&owner),
                        m_name,
                        descriptor.as_deref(),
                        proc_macro2::Span::call_site(),
                        "#[access_widener(method)]",
                    ) {
                        return err.to_compile_error().into();
                    }
            } else if target_kind == "field"
                && let Some(ref f_name) = name
                    && let Err(err) = validate_field_ref(
                        idx,
                        &owner,
                        f_name,
                        proc_macro2::Span::call_site(),
                        "#[access_widener(field)]",
                    ) {
                        return err.to_compile_error().into();
                    }
        }

    let meta_static = emit_metadata_static(&ModMetadataRecord::AccessWidener(AccessWidenerRule {
        access,
        target_kind,
        owner,
        name,
        descriptor,
    }));
    let item_ts: proc_macro2::TokenStream = item.into();
    quote! {
        #item_ts
        #meta_static
    }
    .into()
}
