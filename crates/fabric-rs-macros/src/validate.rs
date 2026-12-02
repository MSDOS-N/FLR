//! Shared compile-time `.flridx` validation and typed hook signature codegen
//! for `#[mixin]` and `#[subclass]` proc-macros.

use std::collections::HashSet;

use fabric_rs_core::descriptor::{JvmType, MethodDescriptor};
use fabric_rs_core::index::SdkIndex;
use fabric_rs_core::query::{is_mc_or_fabric_class, suggest_similar};
use proc_macro2::{Span, TokenStream};
use quote::{format_ident, quote};
use syn::{GenericArgument, PathArguments, ReturnType, Signature, Type};

use crate::context::{project_context, sdk_index};

/// Returns the `.flridx` index for compile-time validation ONLY when it is loaded AND either
/// `FLR_STRICT_VALIDATE=1` or the index's `mc_version` matches `[package.metadata.fabric.toolchain]`.
pub fn active_validation_index() -> Option<&'static SdkIndex> {
    let idx = sdk_index()?;
    let strict = std::env::var("FLR_STRICT_VALIDATE")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false);
    if strict || idx.mc_version == project_context().mc_version {
        Some(idx)
    } else {
        None
    }
}

pub fn validate_class_ref(
    idx: &SdkIndex,
    class_name: &str,
    span: Span,
    label: &str,
) -> Result<(), syn::Error> {
    let norm = class_name.replace('.', "/");
    if idx.find_class(&norm).is_some() || !is_mc_or_fabric_class(&norm) {
        return Ok(());
    }
    let suggestions = suggest_similar(&norm, idx.classes.keys().map(String::as_str), 4);
    let hint = if suggestions.is_empty() {
        String::new()
    } else {
        format!(" Did you mean: {}?", suggestions.join(", "))
    };
    Err(syn::Error::new(
        span,
        format!(
            "[fabric-rs] Unknown class `{norm}` for {label} (MC `{}`).{hint} Pass `validate = false` to skip .flridx verification.",
            idx.mc_version
        ),
    ))
}

pub fn validate_constructor_ref(
    idx: &SdkIndex,
    owner: &str,
    ctor_desc: &str,
    span: Span,
) -> Result<(), syn::Error> {
    let norm = owner.replace('.', "/");
    let Some(cls) = idx.find_class(&norm) else {
        return Ok(());
    };
    let ctors: Vec<&str> = cls
        .methods
        .iter()
        .filter(|m| m.name == "<init>")
        .map(|m| m.descriptor.as_str())
        .collect();
    if ctors.contains(&ctor_desc) {
        return Ok(());
    }
    Err(syn::Error::new(
        span,
        format!(
            "[fabric-rs] Constructor `{ctor_desc}` not found on superclass `{norm}` (MC `{}`). Available constructors: [{}]. Pass `validate = false` to skip.",
            idx.mc_version,
            ctors.join(", ")
        ),
    ))
}

pub fn split_method_and_desc(raw: &str) -> (&str, Option<&str>) {
    let s = raw.trim();
    if let Some(pos) = s.find('(') {
        (&s[..pos], Some(&s[pos..]))
    } else {
        (s, None)
    }
}

pub fn validate_method_ref(
    idx: &SdkIndex,
    owners: &[String],
    raw_method: &str,
    desc_opt: Option<&str>,
    span: Span,
    label: &str,
) -> Result<(), syn::Error> {
    let (m_name, embedded_desc) = split_method_and_desc(raw_method);
    let effective_desc = desc_opt.filter(|d| !d.is_empty()).or(embedded_desc);

    let known_owners: Vec<String> = owners
        .iter()
        .map(|o| o.replace('.', "/"))
        .filter(|o| idx.find_class(o).is_some())
        .collect();
    if known_owners.is_empty() {
        return Ok(());
    }

    for owner in &known_owners {
        if idx.resolve_method(owner, m_name, effective_desc).is_some() {
            return Ok(());
        }
    }

    // Collect overloads matching the exact name or similar method names across hierarchy.
    let mut matching_overloads = Vec::new();
    let mut all_names = Vec::new();
    for owner in &known_owners {
        let mut queue = std::collections::VecDeque::from([owner.clone()]);
        let mut visited = HashSet::new();
        while let Some(curr) = queue.pop_front() {
            if !visited.insert(curr.clone()) {
                continue;
            }
            if let Some(cls) = idx.find_class(&curr) {
                for m in &cls.methods {
                    all_names.push(m.name.as_str());
                    if m.name == m_name || m.runtime_name == m_name {
                        matching_overloads.push(format!("{}{}", m.name, m.descriptor));
                    }
                }
                if let Some(sup) = &cls.super_name {
                    queue.push_back(sup.clone());
                }
                for iface in &cls.interfaces {
                    queue.push_back(iface.clone());
                }
            }
        }
    }

    if !matching_overloads.is_empty() {
        matching_overloads.sort();
        matching_overloads.dedup();
        return Err(syn::Error::new(
            span,
            format!(
                "[fabric-rs] Method `{m_name}` exists on `{}` for {label} (MC `{}`), but descriptor `{}` does not match. Available signatures: [{}].",
                known_owners[0],
                idx.mc_version,
                effective_desc.unwrap_or("<unspecified>"),
                matching_overloads.join(", ")
            ),
        ));
    }

    let suggestions = suggest_similar(m_name, all_names, 4);
    let hint = if suggestions.is_empty() {
        String::new()
    } else {
        format!(" Did you mean: {}?", suggestions.join(", "))
    };
    Err(syn::Error::new(
        span,
        format!(
            "[fabric-rs] Method `{m_name}` not found on `{}` for {label} (MC `{}`).{hint} Pass `optional = true` or `validate = false` for cross-version hooks.",
            known_owners[0], idx.mc_version
        ),
    ))
}

pub fn validate_field_ref(
    idx: &SdkIndex,
    owner: &str,
    field_name: &str,
    span: Span,
    label: &str,
) -> Result<(), syn::Error> {
    let norm = owner.replace('.', "/");
    if idx.find_class(&norm).is_none() {
        return Ok(());
    }
    if idx.resolve_field(&norm, field_name).is_some() {
        return Ok(());
    }
    let mut all_fields = Vec::new();
    let mut queue = std::collections::VecDeque::from([norm.clone()]);
    let mut visited = HashSet::new();
    while let Some(curr) = queue.pop_front() {
        if !visited.insert(curr.clone()) {
            continue;
        }
        if let Some(cls) = idx.find_class(&curr) {
            for f in &cls.fields {
                all_fields.push(f.name.as_str());
            }
            if let Some(sup) = &cls.super_name {
                queue.push_back(sup.clone());
            }
        }
    }
    let suggestions = suggest_similar(field_name, all_fields, 4);
    let hint = if suggestions.is_empty() {
        String::new()
    } else {
        format!(" Did you mean: {}?", suggestions.join(", "))
    };
    Err(syn::Error::new(
        span,
        format!(
            "[fabric-rs] Field `{field_name}` not found on `{norm}` for {label} (MC `{}`).{hint} Pass `validate = false` to skip.",
            idx.mc_version
        ),
    ))
}

// ---------------------------------------------------------------------------
// Typed Parameter & Return Value Parsing / Codegen (Audit Item 5.2)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub enum ParamTypeKind {
    Bool,
    I8,
    I16,
    U16,
    I32,
    I64,
    F32,
    F64,
    String,
    JObjectOwned,
    JObjectRef,
    McObjectRef(Box<Type>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReturnStyle {
    JObject,
    ResultJObject,
    Unit,
    ResultUnit,
    Bool,
    ResultBool,
    I32,
    ResultI32,
    I64,
    ResultI64,
    F32,
    ResultF32,
    F64,
    ResultF64,
    String,
    ResultString,
    InteractionResult,
    ResultInteractionResult,
}

fn type_last_ident(ty: &Type) -> Option<String> {
    if let Type::Path(tp) = ty {
        tp.path.segments.last().map(|s| s.ident.to_string())
    } else {
        None
    }
}

fn strip_explicit_lifetimes(ty: &Type) -> Type {
    let mut cloned = ty.clone();
    if let Type::Path(ref mut tp) = cloned {
        for seg in tp.path.segments.iter_mut() {
            if let PathArguments::AngleBracketed(ab) = &mut seg.arguments {
                for arg in ab.args.iter_mut() {
                    if let GenericArgument::Lifetime(lt) = arg {
                        *lt = syn::Lifetime::new("'_", lt.span());
                    }
                }
            }
        }
    }
    cloned
}

pub fn is_jobject_slice_arg(ty: &Type) -> bool {
    if let Type::Reference(r) = ty
        && let Type::Slice(sl) = &*r.elem {
            return type_last_ident(&sl.elem).as_deref() == Some("JObject");
        }
    false
}

pub fn is_ref_type(ty: &Type) -> bool {
    matches!(ty, Type::Reference(_))
}

pub fn is_i64_type(ty: &Type) -> bool {
    matches!(type_last_ident(ty).as_deref(), Some("i64" | "jlong"))
}

pub fn classify_param_type(ty: &Type) -> Result<ParamTypeKind, syn::Error> {
    match ty {
        Type::Reference(r) => {
            if let Some(last) = type_last_ident(&r.elem) {
                if last == "JObject" {
                    return Ok(ParamTypeKind::JObjectRef);
                }
                if last == "str" {
                    return Ok(ParamTypeKind::String);
                }
            }
            if matches!(&*r.elem, Type::Path(_)) {
                return Ok(ParamTypeKind::McObjectRef(Box::new(strip_explicit_lifetimes(
                    &r.elem,
                ))));
            }
            Err(syn::Error::new_spanned(
                ty,
                "Unsupported reference parameter type in hook function",
            ))
        }
        Type::Path(_) => match type_last_ident(ty).as_deref() {
            Some("bool") => Ok(ParamTypeKind::Bool),
            Some("i8") => Ok(ParamTypeKind::I8),
            Some("i16") => Ok(ParamTypeKind::I16),
            Some("u16") => Ok(ParamTypeKind::U16),
            Some("i32") => Ok(ParamTypeKind::I32),
            Some("i64" | "jlong") => Ok(ParamTypeKind::I64),
            Some("f32") => Ok(ParamTypeKind::F32),
            Some("f64") => Ok(ParamTypeKind::F64),
            Some("String") => Ok(ParamTypeKind::String),
            Some("JObject") => Ok(ParamTypeKind::JObjectOwned),
            other => Err(syn::Error::new_spanned(
                ty,
                format!(
                    "Unsupported owned parameter type `{}` in typed hook; pass Java wrappers by reference (e.g. `&BlockState<'_>`) or use primitive/String/JObject",
                    other.unwrap_or("unknown")
                ),
            )),
        },
        _ => Err(syn::Error::new_spanned(
            ty,
            "Unsupported parameter type in typed hook function",
        )),
    }
}

pub fn classify_return_style(ret: &ReturnType) -> ReturnStyle {
    let ReturnType::Type(_, ty) = ret else {
        return ReturnStyle::Unit;
    };
    if let Type::Tuple(t) = &**ty
        && t.elems.is_empty() {
            return ReturnStyle::Unit;
        }
    if let Type::Path(tp) = &**ty
        && let Some(seg) = tp.path.segments.last() {
            let ident = seg.ident.to_string();
            if ident == "Result" {
                if let PathArguments::AngleBracketed(ab) = &seg.arguments
                    && let Some(GenericArgument::Type(ok_ty)) = ab.args.first() {
                        if let Type::Tuple(t) = ok_ty
                            && t.elems.is_empty() {
                                return ReturnStyle::ResultUnit;
                            }
                        return match type_last_ident(ok_ty).as_deref() {
                            Some("bool") => ReturnStyle::ResultBool,
                            Some("i32") => ReturnStyle::ResultI32,
                            Some("i64") => ReturnStyle::ResultI64,
                            Some("f32") => ReturnStyle::ResultF32,
                            Some("f64") => ReturnStyle::ResultF64,
                            Some("String") => ReturnStyle::ResultString,
                            Some("InteractionResult") => ReturnStyle::ResultInteractionResult,
                            _ => ReturnStyle::ResultJObject,
                        };
                    }
                return ReturnStyle::ResultJObject;
            }
            return match ident.as_str() {
                "bool" => ReturnStyle::Bool,
                "i32" => ReturnStyle::I32,
                "i64" => ReturnStyle::I64,
                "f32" => ReturnStyle::F32,
                "f64" => ReturnStyle::F64,
                "String" => ReturnStyle::String,
                "InteractionResult" => ReturnStyle::InteractionResult,
                _ => ReturnStyle::JObject,
            };
        }
    ReturnStyle::JObject
}

pub fn check_param_compatibility(
    kind: &ParamTypeKind,
    jvm: &JvmType,
    span: Span,
    idx: usize,
) -> Result<(), syn::Error> {
    let ok = match (kind, jvm) {
        (ParamTypeKind::Bool, JvmType::Boolean) => true,
        (ParamTypeKind::I8, JvmType::Byte) => true,
        (ParamTypeKind::I16, JvmType::Short) => true,
        (ParamTypeKind::U16, JvmType::Char) => true,
        (ParamTypeKind::I32, JvmType::Int) => true,
        (ParamTypeKind::I64, JvmType::Long) => true,
        (ParamTypeKind::F32, JvmType::Float) => true,
        (ParamTypeKind::F64, JvmType::Double) => true,
        (ParamTypeKind::String, JvmType::Object(cls)) => {
            cls == "java/lang/String" || cls == "java/lang/CharSequence" || cls == "java/lang/Object"
        }
        (
            ParamTypeKind::JObjectOwned | ParamTypeKind::JObjectRef | ParamTypeKind::McObjectRef(_),
            JvmType::Object(_) | JvmType::Array(_),
        ) => true,
        _ => false,
    };
    if ok {
        Ok(())
    } else {
        Err(syn::Error::new(
            span,
            format!(
                "[fabric-rs] Typed parameter #{} in hook does not match JVM descriptor type `{}`",
                idx + 1,
                jvm.to_descriptor()
            ),
        ))
    }
}

/// Validates and generates extraction statements + call arguments for typed hook parameters
/// after `fixed_prefix` parameters, reading from `args_vec` inside a JNI trampoline.
pub fn build_typed_args_extraction(
    sig: &Signature,
    fixed_prefix: usize,
    desc: &str,
    allow_empty_injection: bool,
) -> Result<(Vec<TokenStream>, Vec<TokenStream>), syn::Error> {
    let inputs: Vec<&syn::FnArg> = sig.inputs.iter().collect();
    let tail = if inputs.len() > fixed_prefix {
        &inputs[fixed_prefix..]
    } else {
        &[]
    };

    let mut kinds = Vec::with_capacity(tail.len());
    for arg in tail {
        let syn::FnArg::Typed(pt) = arg else {
            return Err(syn::Error::new_spanned(arg, "Unexpected `self` parameter"));
        };
        kinds.push((classify_param_type(&pt.ty)?, pt.ty.clone()));
    }

    if !desc.is_empty() && !(allow_empty_injection && kinds.is_empty()) {
        let parsed = MethodDescriptor::parse(desc).map_err(|e| {
            syn::Error::new(sig.ident.span(), format!("Invalid JVM descriptor `{desc}`: {e}"))
        })?;
        if kinds.len() != parsed.params.len() {
            return Err(syn::Error::new(
                sig.ident.span(),
                format!(
                    "[fabric-rs] Hook `{}` declares {} typed parameter(s), but JVM descriptor `{desc}` has {} parameter(s)",
                    sig.ident,
                    kinds.len(),
                    parsed.params.len()
                ),
            ));
        }
        for (i, ((kind, ty), jvm_ty)) in kinds.iter().zip(parsed.params.iter()).enumerate() {
            check_param_compatibility(kind, jvm_ty, syn::spanned::Spanned::span(ty), i)?;
        }
    }

    let mut stmts = Vec::with_capacity(kinds.len());
    let mut call_exprs = Vec::with_capacity(kinds.len());
    for (i, (kind, ty)) in kinds.into_iter().enumerate() {
        let var_ident = format_ident!("__flr_arg_{}", i);
        let guard_ident = format_ident!("__flr_guard_{}", i);
        let idx_lit = i;
        let is_str_slice = matches!(&*ty, Type::Reference(r) if type_last_ident(&r.elem).as_deref() == Some("str"));

        let stmt = match &kind {
            ParamTypeKind::Bool => quote! {
                let #var_ident: bool = ::fabric_rs::api::base::unbox_bool(&mut ctx, &args_vec[#idx_lit])?;
            },
            ParamTypeKind::I8 => quote! {
                let #var_ident: i8 = ::fabric_rs::api::base::unbox_int(&mut ctx, &args_vec[#idx_lit])? as i8;
            },
            ParamTypeKind::I16 => quote! {
                let #var_ident: i16 = ::fabric_rs::api::base::unbox_int(&mut ctx, &args_vec[#idx_lit])? as i16;
            },
            ParamTypeKind::U16 => quote! {
                let #var_ident: u16 = ctx.env.call_method(&args_vec[#idx_lit], "charValue", "()C", &[])?.c()?;
            },
            ParamTypeKind::I32 => quote! {
                let #var_ident: i32 = ::fabric_rs::api::base::unbox_int(&mut ctx, &args_vec[#idx_lit])?;
            },
            ParamTypeKind::I64 => quote! {
                let #var_ident: i64 = ::fabric_rs::api::base::unbox_long(&mut ctx, &args_vec[#idx_lit])?;
            },
            ParamTypeKind::F32 => quote! {
                let #var_ident: f32 = ::fabric_rs::api::base::unbox_float(&mut ctx, &args_vec[#idx_lit])?;
            },
            ParamTypeKind::F64 => quote! {
                let #var_ident: f64 = ::fabric_rs::api::base::unbox_double(&mut ctx, &args_vec[#idx_lit])?;
            },
            ParamTypeKind::String => quote! {
                let #var_ident: String = if args_vec[#idx_lit].is_null() {
                    String::new()
                } else {
                    ctx.get_string(&args_vec[#idx_lit])?
                };
            },
            ParamTypeKind::JObjectOwned => quote! {
                let #var_ident = unsafe { ::fabric_rs::jni::objects::JObject::from_raw(args_vec[#idx_lit].as_raw()) };
            },
            ParamTypeKind::JObjectRef => quote! {
                let #var_ident = &args_vec[#idx_lit];
            },
            ParamTypeKind::McObjectRef(inner_ty) => quote! {
                let #guard_ident = ctx.borrow::<#inner_ty>(&args_vec[#idx_lit]);
                let #var_ident = &*#guard_ident;
            },
        };
        stmts.push(stmt);
        if is_str_slice {
            call_exprs.push(quote! { &#var_ident });
        } else {
            call_exprs.push(quote! { #var_ident });
        }
    }

    Ok((stmts, call_exprs))
}

/// Builds `(binding_stmt, arg_expr)` for a hook's Java `this` parameter (`JObject`, `&JObject`, or `&Wrapper<'_>`).
pub fn build_this_binding(
    arg: Option<&syn::FnArg>,
) -> Result<(TokenStream, TokenStream), syn::Error> {
    let Some(syn::FnArg::Typed(pt)) = arg else {
        return Ok((
            quote! {},
            quote! { unsafe { ::fabric_rs::jni::objects::JObject::from_raw(this_raw) } },
        ));
    };
    match classify_param_type(&pt.ty)? {
        ParamTypeKind::JObjectOwned => Ok((
            quote! {
                let __flr_this = unsafe { ::fabric_rs::jni::objects::JObject::from_raw(this_raw) };
            },
            quote! { __flr_this },
        )),
        ParamTypeKind::JObjectRef => Ok((
            quote! {
                let __flr_this = ::std::mem::ManuallyDrop::new(unsafe { ::fabric_rs::jni::objects::JObject::from_raw(this_raw) });
            },
            quote! { &*__flr_this },
        )),
        ParamTypeKind::McObjectRef(inner_ty) => Ok((
            quote! {
                let __flr_this_raw = ::std::mem::ManuallyDrop::new(unsafe { ::fabric_rs::jni::objects::JObject::from_raw(this_raw) });
                let __flr_this_guard = ctx.borrow::<#inner_ty>(&*__flr_this_raw);
            },
            quote! { &*__flr_this_guard },
        )),
        _ => Err(syn::Error::new_spanned(
            &pt.ty,
            "Hook `this` parameter must be `JObject<'_>`, `&JObject<'_>`, or `&McObjectWrapper<'_>`",
        )),
    }
}

/// Wraps a hook call expression in the conversion expected by a trampoline returning `JObject`.
pub fn wrap_return_to_jobject(style: ReturnStyle, raw_call: TokenStream) -> TokenStream {
    match style {
        ReturnStyle::ResultJObject => quote! {
            let res: ::fabric_rs::jni::objects::JObject = (#raw_call)?;
            Ok::<_, ::fabric_rs::FabricError>(res)
        },
        ReturnStyle::JObject => quote! {
            let res: ::fabric_rs::jni::objects::JObject = #raw_call;
            Ok::<_, ::fabric_rs::FabricError>(res)
        },
        ReturnStyle::ResultUnit => quote! {
            (#raw_call)?;
            Ok::<_, ::fabric_rs::FabricError>(::fabric_rs::jni::objects::JObject::null())
        },
        ReturnStyle::Unit => quote! {
            #raw_call;
            Ok::<_, ::fabric_rs::FabricError>(::fabric_rs::jni::objects::JObject::null())
        },
        ReturnStyle::ResultBool => quote! {
            let v: bool = (#raw_call)?;
            ::fabric_rs::api::base::box_bool(&mut ctx, v)
        },
        ReturnStyle::Bool => quote! {
            let v: bool = #raw_call;
            ::fabric_rs::api::base::box_bool(&mut ctx, v)
        },
        ReturnStyle::ResultI32 => quote! {
            let v: i32 = (#raw_call)?;
            ::fabric_rs::api::base::box_int(&mut ctx, v)
        },
        ReturnStyle::I32 => quote! {
            let v: i32 = #raw_call;
            ::fabric_rs::api::base::box_int(&mut ctx, v)
        },
        ReturnStyle::ResultI64 => quote! {
            let v: i64 = (#raw_call)?;
            ::fabric_rs::api::base::box_long(&mut ctx, v)
        },
        ReturnStyle::I64 => quote! {
            let v: i64 = #raw_call;
            ::fabric_rs::api::base::box_long(&mut ctx, v)
        },
        ReturnStyle::ResultF32 => quote! {
            let v: f32 = (#raw_call)?;
            ::fabric_rs::api::base::box_float(&mut ctx, v)
        },
        ReturnStyle::F32 => quote! {
            let v: f32 = #raw_call;
            ::fabric_rs::api::base::box_float(&mut ctx, v)
        },
        ReturnStyle::ResultF64 => quote! {
            let v: f64 = (#raw_call)?;
            ::fabric_rs::api::base::box_double(&mut ctx, v)
        },
        ReturnStyle::F64 => quote! {
            let v: f64 = #raw_call;
            ::fabric_rs::api::base::box_double(&mut ctx, v)
        },
        ReturnStyle::ResultString => quote! {
            let v: String = (#raw_call)?;
            Ok::<_, ::fabric_rs::FabricError>(::fabric_rs::jni::objects::JObject::from(ctx.new_string(&v)?))
        },
        ReturnStyle::String => quote! {
            let v: String = #raw_call;
            Ok::<_, ::fabric_rs::FabricError>(::fabric_rs::jni::objects::JObject::from(ctx.new_string(&v)?))
        },
        ReturnStyle::ResultInteractionResult => quote! {
            let v: ::fabric_rs::api::InteractionResult = (#raw_call)?;
            ::fabric_rs::api::InteractionResult::to_java(v, &mut ctx)
        },
        ReturnStyle::InteractionResult => quote! {
            let v: ::fabric_rs::api::InteractionResult = #raw_call;
            ::fabric_rs::api::InteractionResult::to_java(v, &mut ctx)
        },
    }
}
