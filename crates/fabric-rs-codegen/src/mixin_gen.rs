//! SpongePowered Mixin `.class`, `MixinTrampolines.class`, JSON config, and refmap generators.

use std::collections::{BTreeMap, HashMap};

use fabric_rs_core::descriptor::{remap_descriptor, JvmType, MethodDescriptor};
use fabric_rs_core::index::SdkIndex;
use fabric_rs_core::manifest::{FabricInjectorConfig, FabricMixinsJson};
use fabric_rs_core::metadata::{MixinMeta, MixinMethodKind, MixinMethodMeta};

use crate::bootstrap_gen::bootstrap_class_name;
use crate::jvm_writer::access_flags::*;
use crate::jvm_writer::opcodes::*;
use crate::jvm_writer::{Annotation, ClassWriter, CodeWriter, ElementValue, MethodWriter};

/// Returns the isolated trampoline class holding native symbols for mixins (`dev/fabricrs/mod_<clean_id>/MixinTrampolines`).
pub fn mixin_trampoline_class(clean_id: &str) -> String {
    format!("dev/fabricrs/mod_{clean_id}/MixinTrampolines")
}

fn build_class_map(index: Option<&SdkIndex>) -> HashMap<String, String> {
    let mut map = HashMap::new();
    if let Some(idx) = index {
        if idx.is_obfuscated {
            for (named, entry) in &idx.classes {
                if named != &entry.runtime_name {
                    map.insert(named.clone(), entry.runtime_name.clone());
                }
            }
        }
    }
    map
}

/// Remaps an `@At(target = ...)` JVM reference (`Lowner;member(desc)ret` or `Lowner;field:desc`)
/// via `SdkIndex` and class map for obfuscated Minecraft targets.
fn remap_at_target(
    raw_target: &str,
    index: Option<&SdkIndex>,
    class_map: &HashMap<String, String>,
) -> String {
    let trimmed = raw_target.trim();
    let Some(idx) = index else {
        return trimmed.to_string();
    };
    if !idx.is_obfuscated {
        return trimmed.to_string();
    }

    if let Some((owner_raw, member_raw)) = trimmed.split_once(';') {
        let owner_named = owner_raw
            .strip_prefix('L')
            .unwrap_or(owner_raw)
            .replace('.', "/");
        let owner_rt = idx
            .find_class(&owner_named)
            .map(|c| c.runtime_name.clone())
            .unwrap_or_else(|| class_map.get(&owner_named).cloned().unwrap_or(owner_named.clone()));

        if let Some(paren) = member_raw.find('(') {
            let m_name = &member_raw[..paren];
            let m_desc = &member_raw[paren..];
            if let Some((_, m)) = idx.resolve_method(&owner_named, m_name, Some(m_desc)) {
                return format!("L{owner_rt};{}{}", m.runtime_name, m.runtime_descriptor);
            }
            let rt_desc = remap_descriptor(m_desc, class_map);
            return format!("L{owner_rt};{m_name}{rt_desc}");
        }

        if let Some((f_name, f_desc)) = member_raw.split_once(':') {
            if let Some((_, f)) = idx.resolve_field(&owner_named, f_name) {
                let rt_desc = if !f.runtime_descriptor.is_empty() {
                    f.runtime_descriptor.clone()
                } else if !f.descriptor.is_empty() {
                    remap_descriptor(&f.descriptor, class_map)
                } else {
                    remap_descriptor(f_desc, class_map)
                };
                return format!("L{owner_rt};{}:{rt_desc}", f.runtime_name);
            }
            let rt_desc = remap_descriptor(f_desc, class_map);
            return format!("L{owner_rt};{f_name}:{rt_desc}");
        }

        return format!("L{owner_rt};{member_raw}");
    }

    if trimmed.starts_with('L') && trimmed.ends_with(';') {
        return remap_descriptor(trimmed, class_map);
    }

    let as_internal = trimmed.replace('.', "/");
    if let Some(cls) = idx.find_class(&as_internal) {
        return cls.runtime_name.clone();
    }
    class_map
        .get(&as_internal)
        .cloned()
        .unwrap_or_else(|| trimmed.to_string())
}

/// Parses `"methodName(desc)"` or `"methodName"` (resolving descriptor via `SdkIndex` if omitted).
fn resolve_target_method(
    target_class: &str,
    method: &MixinMethodMeta,
    index: Option<&SdkIndex>,
    class_map: &HashMap<String, String>,
) -> (String, String, bool) {
    let raw = method.target_method.trim();
    let (named_method, named_desc) = if let Some(paren) = raw.find('(') {
        (raw[..paren].to_string(), raw[paren..].to_string())
    } else if !method.target_desc.is_empty() {
        (raw.to_string(), method.target_desc.clone())
    } else if let Some(idx) = index {
        if let Some((_, m)) = idx.resolve_method(target_class, raw, None) {
            (raw.to_string(), m.descriptor.clone())
        } else {
            (raw.to_string(), "()V".to_string())
        }
    } else {
        (raw.to_string(), "()V".to_string())
    };

    if let Some(idx) = index {
        if let Some((_, m)) = idx.resolve_method(target_class, &named_method, Some(&named_desc)) {
            let is_static = (m.access_flags & ACC_STATIC) != 0;
            if idx.is_obfuscated {
                return (m.runtime_name.clone(), m.runtime_descriptor.clone(), is_static);
            }
            return (named_method, named_desc, is_static);
        }
        if idx.is_obfuscated {
            return (named_method, remap_descriptor(&named_desc, class_map), false);
        }
    }

    (named_method, named_desc, false)
}

/// Synthesizes `MixinTrampolines.class` containing all `public static native` entrypoints
/// referenced by a mod's Mixin methods, so SpongePowered Mixin never sees `native` methods inside `@Mixin` classes.
pub fn generate_mixin_trampolines(
    clean_id: &str,
    mixins: &[MixinMeta],
    java_version: u16,
) -> Result<Option<Vec<u8>>, String> {
    let mut has_native_methods = false;
    let this_cls = mixin_trampoline_class(clean_id);
    let bootstrap_cls = bootstrap_class_name(clean_id);
    let mut cw = ClassWriter::new(&this_cls, "java/lang/Object", ACC_PUBLIC | ACC_SUPER, java_version);

    // Ensure native library is loaded if mixin fires early
    let ensure_mref = cw.cp.add_methodref(&bootstrap_cls, "ensureLoaded", "()V");
    let mut clinit = CodeWriter::new(0, 0);
    clinit.emit_u8(INVOKESTATIC);
    clinit.emit_u16(ensure_mref);
    clinit.emit_u8(RETURN);
    cw.add_method(MethodWriter {
        access_flags: ACC_STATIC,
        name: "<clinit>".to_string(),
        descriptor: "()V".to_string(),
        code: Some(clinit),
        annotations: Vec::new(),
    });

    for mx in mixins {
        for m in &mx.methods {
            let desc = match m.kind {
                MixinMethodKind::Inject => {
                    Some("(Ljava/lang/Object;Ljava/lang/Object;[Ljava/lang/Object;)V")
                }
                MixinMethodKind::Redirect | MixinMethodKind::WrapOperation => {
                    Some("(Ljava/lang/Object;[Ljava/lang/Object;)Ljava/lang/Object;")
                }
                MixinMethodKind::ModifyArg
                | MixinMethodKind::ModifyVariable
                | MixinMethodKind::ModifyReturnValue => {
                    Some("(Ljava/lang/Object;Ljava/lang/Object;)Ljava/lang/Object;")
                }
                MixinMethodKind::Accessor | MixinMethodKind::Invoker => None,
            };

            if let Some(d) = desc {
                has_native_methods = true;
                cw.add_method(MethodWriter {
                    access_flags: ACC_PUBLIC | ACC_STATIC | ACC_NATIVE,
                    name: m.rust_fn_name.clone(),
                    descriptor: d.to_string(),
                    code: None,
                    annotations: Vec::new(),
                });
            }
        }
    }

    if !has_native_methods {
        return Ok(None);
    }
    cw.finish().map(Some)
}

/// Generates a single `@Mixin` `.class` file for SpongePowered Mixin / MixinExtras.
pub fn generate_mixin_class(
    clean_id: &str,
    mixin: &MixinMeta,
    index: Option<&SdkIndex>,
    java_version: u16,
    refmap_out: &mut BTreeMap<String, BTreeMap<String, String>>,
) -> Result<Vec<u8>, String> {
    let pkg = format!("dev/fabricrs/mod_{clean_id}/mixins");
    let mixin_internal = if mixin.mixin_class.contains('/') || mixin.mixin_class.contains('.') {
        mixin.mixin_class.replace('.', "/")
    } else {
        format!("{pkg}/{}", mixin.mixin_class)
    };

    let target_named_internal = mixin.target_class.replace('.', "/");
    let (target_runtime_internal, is_obfuscated) = match index {
        Some(idx) => {
            let rt = idx
                .find_class(&target_named_internal)
                .map(|c| c.runtime_name.clone())
                .unwrap_or_else(|| target_named_internal.clone());
            (rt, idx.is_obfuscated)
        }
        None => (target_named_internal.clone(), false),
    };

    let remap_flag = is_obfuscated && mixin.remap;
    let trampoline_cls = mixin_trampoline_class(clean_id);

    let is_accessor_only = !mixin.methods.is_empty()
        && mixin
            .methods
            .iter()
            .all(|m| matches!(m.kind, MixinMethodKind::Accessor | MixinMethodKind::Invoker));

    let class_flags = if is_accessor_only {
        ACC_PUBLIC | ACC_INTERFACE | ACC_ABSTRACT
    } else {
        ACC_PUBLIC | ACC_SUPER | ACC_ABSTRACT
    };

    let mut cw = ClassWriter::new(&mixin_internal, "java/lang/Object", class_flags, java_version);
    // org.spongepowered.asm.mixin.Mixin has RetentionPolicy.CLASS -> RuntimeInvisibleAnnotations
    cw.add_invisible_annotation(Annotation {
        type_descriptor: "Lorg/spongepowered/asm/mixin/Mixin;".to_string(),
        element_value_pairs: vec![
            (
                "value".to_string(),
                ElementValue::Array(vec![ElementValue::Class(format!(
                    "L{target_runtime_internal};"
                ))]),
            ),
            ("priority".to_string(), ElementValue::Int(mixin.priority)),
            ("remap".to_string(), ElementValue::Boolean(remap_flag)),
        ],
    });

    if !is_accessor_only {
        let obj_init = cw.cp.add_methodref("java/lang/Object", "<init>", "()V");
        let mut ctor = CodeWriter::new(1, 1);
        ctor.emit_aload(0);
        ctor.emit_u8(INVOKESPECIAL);
        ctor.emit_u16(obj_init);
        ctor.emit_u8(RETURN);
        cw.add_method(MethodWriter {
            access_flags: ACC_PUBLIC,
            name: "<init>".to_string(),
            descriptor: "()V".to_string(),
            code: Some(ctor),
            annotations: Vec::new(),
        });
    }

    let mut class_refmap = BTreeMap::new();
    let class_map = build_class_map(index);

    for m in &mixin.methods {
        let (rt_method, rt_desc, is_target_static) =
            resolve_target_method(&target_named_internal, m, index, &class_map);

        let full_named_target = if m.target_method.contains('(') {
            m.target_method.clone()
        } else {
            format!("{}{}", m.target_method, rt_desc)
        };
        let full_rt_target = format!("{rt_method}{rt_desc}");
        if is_obfuscated {
            class_refmap.insert(full_named_target.clone(), format!("L{target_runtime_internal};{full_rt_target}"));
        }

        let parsed_target_desc = MethodDescriptor::parse(&rt_desc)
            .unwrap_or_else(|_| MethodDescriptor {
                params: Vec::new(),
                return_type: JvmType::Void,
            });

        let static_flag = if is_target_static { ACC_STATIC } else { 0 };
        let method_flags = ACC_PRIVATE | static_flag;

        let mut at_pairs = vec![("value".to_string(), ElementValue::String(m.at.clone()))];
        if let Some(ref target_val) = m.at_value {
            let remapped_at = remap_at_target(target_val, index, &class_map);
            if is_obfuscated && remapped_at != *target_val {
                class_refmap.insert(target_val.clone(), remapped_at.clone());
            }
            at_pairs.push(("target".to_string(), ElementValue::String(remapped_at)));
        }
        let at_ann = Annotation {
            type_descriptor: "Lorg/spongepowered/asm/mixin/injection/At;".to_string(),
            element_value_pairs: at_pairs,
        };

        match m.kind {
            MixinMethodKind::Inject => {
                let is_void = parsed_target_desc.return_type == JvmType::Void;
                let ci_desc = if is_void {
                    "Lorg/spongepowered/asm/mixin/injection/callback/CallbackInfo;"
                } else {
                    "Lorg/spongepowered/asm/mixin/injection/callback/CallbackInfoReturnable;"
                };
                let mut inj_params = parsed_target_desc.params.clone();
                inj_params.push(JvmType::parse(ci_desc)?);
                let inj_desc = MethodDescriptor {
                    params: inj_params,
                    return_type: JvmType::Void,
                }
                .to_descriptor();

                let mut slot = if is_target_static { 0u16 } else { 1u16 };
                let mut param_slots = Vec::with_capacity(parsed_target_desc.params.len());
                for p in &parsed_target_desc.params {
                    param_slots.push((slot, p.clone()));
                    slot += p.slot_size();
                }
                let ci_slot = slot;
                let max_locals = slot + 1;

                let obj_cls = cw.cp.add_class("java/lang/Object");
                let tramp_mref = cw.cp.add_methodref(
                    &trampoline_cls,
                    &m.rust_fn_name,
                    "(Ljava/lang/Object;Ljava/lang/Object;[Ljava/lang/Object;)V",
                );

                let mut code = CodeWriter::new(6, max_locals);
                if is_target_static {
                    code.emit_u8(ACONST_NULL);
                } else {
                    code.emit_aload(0);
                }
                code.emit_aload(ci_slot);

                // Build Object[] for target parameters
                code.emit_int_const(param_slots.len() as i32);
                code.emit_u8(ANEWARRAY);
                code.emit_u16(obj_cls);
                for (idx, (pslot, pty)) in param_slots.iter().enumerate() {
                    code.emit_u8(DUP);
                    code.emit_int_const(idx as i32);
                    code.emit_load(pty, *pslot);
                    code.emit_box_if_primitive(&mut cw.cp, pty);
                    code.emit_u8(AASTORE);
                }
                code.emit_u8(INVOKESTATIC);
                code.emit_u16(tramp_mref);
                code.emit_u8(RETURN);

                let ann = Annotation {
                    type_descriptor: "Lorg/spongepowered/asm/mixin/injection/Inject;".to_string(),
                    element_value_pairs: vec![
                        (
                            "method".to_string(),
                            ElementValue::Array(vec![ElementValue::String(full_rt_target.clone())]),
                        ),
                        (
                            "at".to_string(),
                            ElementValue::Array(vec![ElementValue::Annotation(at_ann)]),
                        ),
                        ("cancellable".to_string(), ElementValue::Boolean(m.cancellable)),
                        ("remap".to_string(), ElementValue::Boolean(remap_flag)),
                    ],
                };

                cw.add_method(MethodWriter {
                    access_flags: method_flags,
                    name: format!("flr_inject_{}", m.rust_fn_name),
                    descriptor: inj_desc,
                    code: Some(code),
                    annotations: vec![ann],
                });
            }
            MixinMethodKind::Redirect => {
                let mut slot = if is_target_static { 0u16 } else { 1u16 };
                let mut param_slots = Vec::with_capacity(parsed_target_desc.params.len());
                for p in &parsed_target_desc.params {
                    param_slots.push((slot, p.clone()));
                    slot += p.slot_size();
                }

                let obj_cls = cw.cp.add_class("java/lang/Object");
                let tramp_mref = cw.cp.add_methodref(
                    &trampoline_cls,
                    &m.rust_fn_name,
                    "(Ljava/lang/Object;[Ljava/lang/Object;)Ljava/lang/Object;",
                );
                let mut code = CodeWriter::new(6, slot.max(1));
                if is_target_static {
                    code.emit_u8(ACONST_NULL);
                } else {
                    code.emit_aload(0);
                }
                code.emit_int_const(param_slots.len() as i32);
                code.emit_u8(ANEWARRAY);
                code.emit_u16(obj_cls);
                for (idx, (pslot, pty)) in param_slots.iter().enumerate() {
                    code.emit_u8(DUP);
                    code.emit_int_const(idx as i32);
                    code.emit_load(pty, *pslot);
                    code.emit_box_if_primitive(&mut cw.cp, pty);
                    code.emit_u8(AASTORE);
                }
                code.emit_u8(INVOKESTATIC);
                code.emit_u16(tramp_mref);
                code.emit_unbox_or_cast(&mut cw.cp, &parsed_target_desc.return_type);
                code.emit_return(&parsed_target_desc.return_type);

                let ann = Annotation {
                    type_descriptor: "Lorg/spongepowered/asm/mixin/injection/Redirect;".to_string(),
                    element_value_pairs: vec![
                        (
                            "method".to_string(),
                            ElementValue::Array(vec![ElementValue::String(full_rt_target)]),
                        ),
                        ("at".to_string(), ElementValue::Annotation(at_ann)),
                        ("remap".to_string(), ElementValue::Boolean(remap_flag)),
                    ],
                };
                cw.add_method(MethodWriter {
                    access_flags: method_flags,
                    name: format!("flr_redirect_{}", m.rust_fn_name),
                    descriptor: rt_desc,
                    code: Some(code),
                    annotations: vec![ann],
                });
            }
            MixinMethodKind::ModifyArg
            | MixinMethodKind::ModifyVariable
            | MixinMethodKind::ModifyReturnValue => {
                let single_ty = parsed_target_desc
                    .params
                    .first()
                    .cloned()
                    .unwrap_or(parsed_target_desc.return_type.clone());
                let slot_base = if is_target_static { 0u16 } else { 1u16 };
                let max_locals = slot_base + single_ty.slot_size();
                let tramp_mref = cw.cp.add_methodref(
                    &trampoline_cls,
                    &m.rust_fn_name,
                    "(Ljava/lang/Object;Ljava/lang/Object;)Ljava/lang/Object;",
                );
                let mut code = CodeWriter::new(4, max_locals);
                if is_target_static {
                    code.emit_u8(ACONST_NULL);
                } else {
                    code.emit_aload(0);
                }
                code.emit_load(&single_ty, slot_base);
                code.emit_box_if_primitive(&mut cw.cp, &single_ty);
                code.emit_u8(INVOKESTATIC);
                code.emit_u16(tramp_mref);
                code.emit_unbox_or_cast(&mut cw.cp, &single_ty);
                code.emit_return(&single_ty);

                let sig_desc = MethodDescriptor {
                    params: vec![single_ty.clone()],
                    return_type: single_ty,
                }
                .to_descriptor();

                let ann_desc = match m.kind {
                    MixinMethodKind::ModifyArg => "Lorg/spongepowered/asm/mixin/injection/ModifyArg;",
                    MixinMethodKind::ModifyVariable => "Lorg/spongepowered/asm/mixin/injection/ModifyVariable;",
                    MixinMethodKind::ModifyReturnValue => "Lcom/llamalad7/mixinextras/injector/ModifyReturnValue;",
                    _ => unreachable!(),
                };
                let mut pairs = vec![
                    (
                        "method".to_string(),
                        ElementValue::Array(vec![ElementValue::String(full_rt_target)]),
                    ),
                    ("remap".to_string(), ElementValue::Boolean(remap_flag)),
                ];
                if matches!(m.kind, MixinMethodKind::ModifyArg | MixinMethodKind::ModifyReturnValue) {
                    pairs.push(("at".to_string(), ElementValue::Annotation(at_ann)));
                    if let Some(idx) = m.arg_index {
                        pairs.push(("index".to_string(), ElementValue::Int(idx)));
                    }
                } else {
                    pairs.push(("at".to_string(), ElementValue::Annotation(at_ann)));
                    if let Some(ord) = m.ordinal {
                        pairs.push(("ordinal".to_string(), ElementValue::Int(ord)));
                    }
                }

                cw.add_method(MethodWriter {
                    access_flags: method_flags,
                    name: format!("flr_mod_{}", m.rust_fn_name),
                    descriptor: sig_desc,
                    code: Some(code),
                    annotations: vec![Annotation {
                        type_descriptor: ann_desc.to_string(),
                        element_value_pairs: pairs,
                    }],
                });
            }
            MixinMethodKind::WrapOperation => {
                let op_ty = JvmType::Object("com/llamalad7/mixinextras/injector/wrapoperation/Operation".to_string());
                let mut wrap_params = parsed_target_desc.params.clone();
                wrap_params.push(op_ty);
                let wrap_desc = MethodDescriptor {
                    params: wrap_params.clone(),
                    return_type: parsed_target_desc.return_type.clone(),
                }
                .to_descriptor();

                let mut slot = if is_target_static { 0u16 } else { 1u16 };
                let mut param_slots = Vec::with_capacity(wrap_params.len());
                for p in &wrap_params {
                    param_slots.push((slot, p.clone()));
                    slot += p.slot_size();
                }

                let obj_cls = cw.cp.add_class("java/lang/Object");
                let tramp_mref = cw.cp.add_methodref(
                    &trampoline_cls,
                    &m.rust_fn_name,
                    "(Ljava/lang/Object;[Ljava/lang/Object;)Ljava/lang/Object;",
                );
                let mut code = CodeWriter::new(6, slot.max(1));
                if is_target_static {
                    code.emit_u8(ACONST_NULL);
                } else {
                    code.emit_aload(0);
                }
                code.emit_int_const(param_slots.len() as i32);
                code.emit_u8(ANEWARRAY);
                code.emit_u16(obj_cls);
                for (idx, (pslot, pty)) in param_slots.iter().enumerate() {
                    code.emit_u8(DUP);
                    code.emit_int_const(idx as i32);
                    code.emit_load(pty, *pslot);
                    code.emit_box_if_primitive(&mut cw.cp, pty);
                    code.emit_u8(AASTORE);
                }
                code.emit_u8(INVOKESTATIC);
                code.emit_u16(tramp_mref);
                code.emit_unbox_or_cast(&mut cw.cp, &parsed_target_desc.return_type);
                code.emit_return(&parsed_target_desc.return_type);

                let ann = Annotation {
                    type_descriptor: "Lcom/llamalad7/mixinextras/injector/wrapoperation/WrapOperation;".to_string(),
                    element_value_pairs: vec![
                        (
                            "method".to_string(),
                            ElementValue::Array(vec![ElementValue::String(full_rt_target)]),
                        ),
                        (
                            "at".to_string(),
                            ElementValue::Array(vec![ElementValue::Annotation(at_ann)]),
                        ),
                        ("remap".to_string(), ElementValue::Boolean(remap_flag)),
                    ],
                };
                cw.add_method(MethodWriter {
                    access_flags: method_flags,
                    name: format!("flr_wrap_{}", m.rust_fn_name),
                    descriptor: wrap_desc,
                    code: Some(code),
                    annotations: vec![ann],
                });
            }
            MixinMethodKind::Accessor => {
                let field_named = m.field_name.clone().unwrap_or_else(|| m.rust_fn_name.clone());
                let field_rt = index
                    .and_then(|idx| idx.resolve_field(&target_named_internal, &field_named))
                    .map(|(_, f)| {
                        if is_obfuscated {
                            f.runtime_name.clone()
                        } else {
                            f.name.clone()
                        }
                    })
                    .unwrap_or_else(|| field_named.clone());
                let acc_desc_rt = if is_obfuscated {
                    remap_descriptor(&m.target_desc, &class_map)
                } else {
                    m.target_desc.clone()
                };
                if is_obfuscated {
                    class_refmap.insert(field_named.clone(), field_rt.clone());
                }
                let ann = Annotation {
                    type_descriptor: "Lorg/spongepowered/asm/mixin/gen/Accessor;".to_string(),
                    element_value_pairs: vec![
                        ("value".to_string(), ElementValue::String(field_rt)),
                        ("remap".to_string(), ElementValue::Boolean(remap_flag)),
                    ],
                };
                cw.add_method(MethodWriter {
                    access_flags: ACC_PUBLIC | ACC_ABSTRACT,
                    name: m.rust_fn_name.clone(),
                    descriptor: acc_desc_rt,
                    code: None,
                    annotations: vec![ann],
                });
            }
            MixinMethodKind::Invoker => {
                let ann = Annotation {
                    type_descriptor: "Lorg/spongepowered/asm/mixin/gen/Invoker;".to_string(),
                    element_value_pairs: vec![
                        ("value".to_string(), ElementValue::String(rt_method)),
                        ("remap".to_string(), ElementValue::Boolean(remap_flag)),
                    ],
                };
                cw.add_method(MethodWriter {
                    access_flags: ACC_PUBLIC | ACC_ABSTRACT,
                    name: m.rust_fn_name.clone(),
                    descriptor: rt_desc,
                    code: None,
                    annotations: vec![ann],
                });
            }
        }
    }

    if !class_refmap.is_empty() {
        refmap_out.insert(mixin_internal, class_refmap);
    }

    cw.finish()
}

/// Generates `<mod_id>.mixins.json` only when the mod defines mixins.
pub fn generate_mixins_json(
    clean_id: &str,
    mixins: &[MixinMeta],
    java_version: u16,
    has_refmap: bool,
) -> FabricMixinsJson {
    let pkg_dot = format!("dev.fabricrs.mod_{clean_id}.mixins");
    let compat = match java_version {
        8 => "JAVA_8",
        16 => "JAVA_16",
        17 => "JAVA_17",
        25 => "JAVA_21", // SpongeMixin 0.8.7 uses JAVA_21 as highest enum or JAVA_22+ if supported
        _ => "JAVA_21",
    }
    .to_string();

    let mut common = Vec::new();
    let mut client = Vec::new();
    let mut server = Vec::new();
    for mx in mixins {
        let short = mx
            .mixin_class
            .rsplit(['.', '/'])
            .next()
            .unwrap_or(&mx.mixin_class)
            .to_string();
        match mx.side.as_str() {
            "client" => client.push(short),
            "server" => server.push(short),
            _ => common.push(short),
        }
    }

    FabricMixinsJson {
        required: true,
        min_version: "0.8".to_string(),
        package: pkg_dot,
        compatibility_level: compat,
        mixins: common,
        client,
        server,
        refmap: if has_refmap {
            Some(format!("{clean_id}.refmap.json"))
        } else {
            None
        },
        injectors: FabricInjectorConfig { default_require: 1 },
    }
}

pub fn generate_refmap_json(
    refmap: &BTreeMap<String, BTreeMap<String, String>>,
) -> serde_json::Value {
    serde_json::json!({
        "mappings": refmap,
        "data": {
            "named:intermediary": refmap
        }
    })
}
