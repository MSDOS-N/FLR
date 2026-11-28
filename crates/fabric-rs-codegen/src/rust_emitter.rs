//! Typed Rust wrapper code emitter for `bind_class!` and `cargo fabric bindings`.

use std::collections::{HashMap, HashSet};

use fabric_rs_core::descriptor::{JvmType, MethodDescriptor};
use fabric_rs_core::index::{ClassEntry, SdkIndex};

use crate::jvm_writer::access_flags::*;

fn to_snake_case(name: &str) -> String {
    let mut out = String::with_capacity(name.len() + 4);
    for (i, ch) in name.chars().enumerate() {
        if ch.is_uppercase() {
            if i > 0 {
                out.push('_');
            }
            out.push(ch.to_ascii_lowercase());
        } else {
            out.push(ch);
        }
    }
    out
}

fn sanitize_rust_ident(raw: &str) -> String {
    let snake = to_snake_case(raw);
    match snake.as_str() {
        "type" | "match" | "loop" | "mod" | "impl" | "trait" | "struct" | "enum" | "fn"
        | "let" | "mut" | "ref" | "self" | "Self" | "super" | "crate" | "use" | "pub"
        | "as" | "in" | "for" | "if" | "else" | "while" | "return" | "break" | "continue"
        | "const" | "static" | "unsafe" | "async" | "await" | "dyn" | "move" | "where" => {
            format!("r_{snake}")
        }
        _ => snake,
    }
}

fn short_type_tag(ty: &JvmType) -> String {
    match ty {
        JvmType::Void => "void".to_string(),
        JvmType::Boolean => "bool".to_string(),
        JvmType::Byte => "i8".to_string(),
        JvmType::Char => "char".to_string(),
        JvmType::Short => "i16".to_string(),
        JvmType::Int => "i32".to_string(),
        JvmType::Long => "i64".to_string(),
        JvmType::Float => "f32".to_string(),
        JvmType::Double => "f64".to_string(),
        JvmType::Object(internal) => internal
            .rsplit(['/', '$'])
            .next()
            .unwrap_or("obj")
            .to_ascii_lowercase(),
        JvmType::Array(elem) => format!("{}_arr", short_type_tag(elem)),
    }
}

fn rust_param_sig(ty: &JvmType) -> (&'static str, String) {
    match ty {
        JvmType::Boolean => ("bool", "bool".to_string()),
        JvmType::Byte => ("i8", "i8".to_string()),
        JvmType::Char => ("u16", "u16".to_string()),
        JvmType::Short => ("i16", "i16".to_string()),
        JvmType::Int => ("i32", "i32".to_string()),
        JvmType::Long => ("i64", "i64".to_string()),
        JvmType::Float => ("f32", "f32".to_string()),
        JvmType::Double => ("f64", "f64".to_string()),
        JvmType::Object(internal) if internal == "java/lang/String" => ("&str", "&str".to_string()),
        JvmType::Object(_) | JvmType::Array(_) => {
            ("jobject", "&::fabric_rs::jni::objects::JObject<'local>".to_string())
        }
        JvmType::Void => ("()", "()".to_string()),
    }
}

fn rust_return_sig(ty: &JvmType) -> String {
    match ty {
        JvmType::Void => "()".to_string(),
        JvmType::Boolean => "bool".to_string(),
        JvmType::Byte => "i8".to_string(),
        JvmType::Char => "u16".to_string(),
        JvmType::Short => "i16".to_string(),
        JvmType::Int => "i32".to_string(),
        JvmType::Long => "i64".to_string(),
        JvmType::Float => "f32".to_string(),
        JvmType::Double => "f64".to_string(),
        JvmType::Object(internal) if internal == "java/lang/String" => "String".to_string(),
        JvmType::Object(_) | JvmType::Array(_) => {
            "::fabric_rs::jni::objects::JObject<'local>".to_string()
        }
    }
}

/// Emits idiomatic, cached JNI Rust bindings for any Java class in `SdkIndex`.
/// Used by `bind_class!` proc-macro and `cargo fabric bindings`.
pub fn emit_rust_binding(
    class: &ClassEntry,
    rust_struct_name: Option<&str>,
    _index: Option<&SdkIndex>,
) -> String {
    let struct_name = rust_struct_name
        .map(str::to_string)
        .unwrap_or_else(|| {
            class
                .name
                .rsplit(['/', '$'])
                .next()
                .unwrap_or("BoundJavaClass")
                .to_string()
        });
    let internal_name = &class.name;

    let mut out = String::new();
    out.push_str(&format!(
        r#"#[repr(transparent)]
#[derive(Debug)]
pub struct {struct_name}<'local> {{
    obj: ::fabric_rs::jni::objects::JObject<'local>,
}}

impl<'local> {struct_name}<'local> {{
    pub const INTERNAL_NAME: &'static str = "{internal_name}";

    pub fn from_raw(obj: ::fabric_rs::jni::objects::JObject<'local>) -> Self {{
        Self {{ obj }}
    }}

    pub fn as_raw(&self) -> &::fabric_rs::jni::objects::JObject<'local> {{
        &self.obj
    }}

    pub fn into_raw(self) -> ::fabric_rs::jni::objects::JObject<'local> {{
        self.obj
    }}
"#,
    ));

    let mut used_fn_names: HashSet<String> = HashSet::new();
    used_fn_names.insert("from_raw".to_string());
    used_fn_names.insert("as_raw".to_string());
    used_fn_names.insert("into_raw".to_string());

    // Emit public methods & constructors
    let mut method_name_counts: HashMap<String, usize> = HashMap::new();
    for m in &class.methods {
        if (m.access_flags & ACC_PUBLIC) == 0 || (m.access_flags & ACC_SYNTHETIC) != 0 {
            continue;
        }
        let base = if m.name == "<init>" {
            "new".to_string()
        } else {
            sanitize_rust_ident(&m.name)
        };
        *method_name_counts.entry(base).or_insert(0) += 1;
    }

    for (m_idx, m) in class.methods.iter().enumerate() {
        if (m.access_flags & ACC_PUBLIC) == 0
            || (m.access_flags & ACC_SYNTHETIC) != 0
            || m.name == "<clinit>"
        {
            continue;
        }
        let Ok(parsed) = MethodDescriptor::parse(&m.descriptor) else {
            continue;
        };

        let is_ctor = m.name == "<init>";
        let is_static = (m.access_flags & ACC_STATIC) != 0;
        let base_name = if is_ctor {
            "new".to_string()
        } else {
            sanitize_rust_ident(&m.name)
        };

        let mut rust_fn = if method_name_counts.get(&base_name).copied().unwrap_or(0) > 1 {
            if parsed.params.is_empty() {
                base_name.clone()
            } else {
                let suffix: Vec<String> = parsed.params.iter().map(short_type_tag).collect();
                format!("{base_name}_{}", suffix.join("_"))
            }
        } else {
            base_name.clone()
        };
        while !used_fn_names.insert(rust_fn.clone()) {
            rust_fn = format!("{base_name}_{m_idx}");
        }

        let mut params_decl = Vec::new();
        let mut arg_conversions = Vec::new();
        let mut jvalue_exprs = Vec::new();
        if !is_ctor && !is_static {
            params_decl.push("&self".to_string());
        }
        params_decl.push("ctx: &mut ::fabric_rs::JvmContext<'local>".to_string());

        for (i, p) in parsed.params.iter().enumerate() {
            let (kind, ty_str) = rust_param_sig(p);
            let pname = format!("arg{i}");
            params_decl.push(format!("{pname}: {ty_str}"));
            match kind {
                "&str" => {
                    let jstr_var = format!("jstr_{i}");
                    arg_conversions.push(format!(
                        "let {jstr_var} = ctx.env.new_string({pname})?;"
                    ));
                    jvalue_exprs.push(format!(
                        "::fabric_rs::jni::objects::JValue::Object(&{jstr_var}.into())"
                    ));
                }
                "jobject" => {
                    jvalue_exprs.push(format!(
                        "::fabric_rs::jni::objects::JValue::Object({pname})"
                    ));
                }
                "bool" => {
                    jvalue_exprs.push(format!(
                        "::fabric_rs::jni::objects::JValue::Bool(u8::from({pname}))"
                    ));
                }
                "i8" => jvalue_exprs.push(format!("::fabric_rs::jni::objects::JValue::Byte({pname})")),
                "u16" => jvalue_exprs.push(format!("::fabric_rs::jni::objects::JValue::Char({pname})")),
                "i16" => jvalue_exprs.push(format!("::fabric_rs::jni::objects::JValue::Short({pname})")),
                "i32" => jvalue_exprs.push(format!("::fabric_rs::jni::objects::JValue::Int({pname})")),
                "i64" => jvalue_exprs.push(format!("::fabric_rs::jni::objects::JValue::Long({pname})")),
                "f32" => jvalue_exprs.push(format!("::fabric_rs::jni::objects::JValue::Float({pname})")),
                "f64" => jvalue_exprs.push(format!("::fabric_rs::jni::objects::JValue::Double({pname})")),
                _ => {}
            }
        }

        let ret_str = if is_ctor {
            "Self".to_string()
        } else {
            rust_return_sig(&parsed.return_type)
        };

        let java_mname = &m.name;
        let java_desc = &m.descriptor;
        let conv_block = arg_conversions.join("\n        ");
        let args_array = jvalue_exprs.join(", ");

        let body = if is_ctor {
            format!(
                r#"        {conv_block}
        static CTOR_ID: ::std::sync::OnceLock<::fabric_rs::jni_cache::CachedMethodId> = ::std::sync::OnceLock::new();
        let obj = ::fabric_rs::jni_cache::new_object_cached(
            &CTOR_ID,
            &mut ctx.env,
            Self::INTERNAL_NAME,
            "{java_desc}",
            &[{args_array}],
        )?;
        Ok(Self::from_raw(obj))"#
            )
        } else {
            let ret_conv = match &parsed.return_type {
                JvmType::Void => "res.v()?; Ok(())".to_string(),
                JvmType::Boolean => "Ok(res.z()?)".to_string(),
                JvmType::Byte => "Ok(res.b()?)".to_string(),
                JvmType::Char => "Ok(res.c()?)".to_string(),
                JvmType::Short => "Ok(res.s()?)".to_string(),
                JvmType::Int => "Ok(res.i()?)".to_string(),
                JvmType::Long => "Ok(res.j()?)".to_string(),
                JvmType::Float => "Ok(res.f()?)".to_string(),
                JvmType::Double => "Ok(res.d()?)".to_string(),
                JvmType::Object(internal) if internal == "java/lang/String" => {
                    "let obj = res.l()?; let jstr = ::fabric_rs::jni::objects::JString::from(obj); Ok(ctx.env.get_string(&jstr)?.into())".to_string()
                }
                JvmType::Object(_) | JvmType::Array(_) => "Ok(res.l()?)".to_string(),
            };

            if is_static {
                format!(
                    r#"        {conv_block}
        static METHOD_ID: ::std::sync::OnceLock<::fabric_rs::jni_cache::CachedStaticMethodId> = ::std::sync::OnceLock::new();
        let res = ::fabric_rs::jni_cache::call_static_method_cached(
            &METHOD_ID,
            &mut ctx.env,
            Self::INTERNAL_NAME,
            "{java_mname}",
            "{java_desc}",
            &[{args_array}],
        )?;
        {ret_conv}"#
                )
            } else {
                format!(
                    r#"        {conv_block}
        static METHOD_ID: ::std::sync::OnceLock<::fabric_rs::jni_cache::CachedMethodId> = ::std::sync::OnceLock::new();
        let res = ::fabric_rs::jni_cache::call_method_cached(
            &METHOD_ID,
            &mut ctx.env,
            &self.obj,
            Self::INTERNAL_NAME,
            "{java_mname}",
            "{java_desc}",
            &[{args_array}],
        )?;
        {ret_conv}"#
                )
            }
        };

        out.push_str(&format!(
            r#"    pub fn {rust_fn}({}) -> Result<{ret_str}, ::fabric_rs::FabricError> {{
{body}
    }}

"#,
            params_decl.join(", ")
        ));
    }

    // Emit public fields (getters)
    for (f_idx, f) in class.fields.iter().enumerate() {
        if (f.access_flags & ACC_PUBLIC) == 0 || (f.access_flags & ACC_SYNTHETIC) != 0 {
            continue;
        }
        let Ok(fty) = JvmType::parse(&f.descriptor) else {
            continue;
        };
        let is_static = (f.access_flags & ACC_STATIC) != 0;
        let base_get = format!("field_{}", sanitize_rust_ident(&f.name));
        let mut rust_fn = base_get.clone();
        if !used_fn_names.insert(rust_fn.clone()) {
            rust_fn = format!("{base_get}_{f_idx}");
            used_fn_names.insert(rust_fn.clone());
        }
        let ret_str = rust_return_sig(&fty);
        let f_name = &f.name;
        let f_desc = &f.descriptor;

        let ret_conv = match &fty {
            JvmType::Boolean => "Ok(val.z()?)".to_string(),
            JvmType::Byte => "Ok(val.b()?)".to_string(),
            JvmType::Char => "Ok(val.c()?)".to_string(),
            JvmType::Short => "Ok(val.s()?)".to_string(),
            JvmType::Int => "Ok(val.i()?)".to_string(),
            JvmType::Long => "Ok(val.j()?)".to_string(),
            JvmType::Float => "Ok(val.f()?)".to_string(),
            JvmType::Double => "Ok(val.d()?)".to_string(),
            JvmType::Object(internal) if internal == "java/lang/String" => {
                "let obj = val.l()?; let jstr = ::fabric_rs::jni::objects::JString::from(obj); Ok(ctx.env.get_string(&jstr)?.into())".to_string()
            }
            JvmType::Object(_) | JvmType::Array(_) => "Ok(val.l()?)".to_string(),
            JvmType::Void => continue,
        };

        if is_static {
            out.push_str(&format!(
                r#"    pub fn {rust_fn}(ctx: &mut ::fabric_rs::JvmContext<'local>) -> Result<{ret_str}, ::fabric_rs::FabricError> {{
        static FIELD_ID: ::std::sync::OnceLock<::fabric_rs::jni_cache::CachedStaticFieldId> = ::std::sync::OnceLock::new();
        let val = ::fabric_rs::jni_cache::get_static_field_cached(
            &FIELD_ID,
            &mut ctx.env,
            Self::INTERNAL_NAME,
            "{f_name}",
            "{f_desc}",
        )?;
        {ret_conv}
    }}

"#
            ));
        } else {
            out.push_str(&format!(
                r#"    pub fn {rust_fn}(&self, ctx: &mut ::fabric_rs::JvmContext<'local>) -> Result<{ret_str}, ::fabric_rs::FabricError> {{
        static FIELD_ID: ::std::sync::OnceLock<::fabric_rs::jni_cache::CachedFieldId> = ::std::sync::OnceLock::new();
        let val = ::fabric_rs::jni_cache::get_field_cached(
            &FIELD_ID,
            &mut ctx.env,
            &self.obj,
            Self::INTERNAL_NAME,
            "{f_name}",
            "{f_desc}",
        )?;
        {ret_conv}
    }}

"#
            ));
        }
    }

    out.push_str(&format!(
        r#"}}

impl<'local> AsRef<::fabric_rs::jni::objects::JObject<'local>> for {struct_name}<'local> {{
    fn as_ref(&self) -> &::fabric_rs::jni::objects::JObject<'local> {{
        &self.obj
    }}
}}

impl<'local> ::fabric_rs::McObject<'local> for {struct_name}<'local> {{
    const JAVA_CLASS: &'static str = "{internal_name}";
    fn from_jobject(obj: ::fabric_rs::jni::objects::JObject<'local>) -> Self {{
        Self::from_raw(obj)
    }}
}}
"#
    ));

    out
}
