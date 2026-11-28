//! Mojang ProGuard mapping parser (`client_mappings.txt`) and Intermediary merger.

use std::collections::HashMap;

use crate::descriptor::{remap_descriptor, JvmType};
use crate::tiny::{ClassMapping, FieldMapping, MethodMapping, TinyMappings};

#[derive(Debug, Clone)]
pub struct MojmapMethod {
    pub named: String,
    pub obf: String,
    pub named_desc: String,
}

#[derive(Debug, Clone)]
pub struct MojmapField {
    pub named: String,
    pub obf: String,
    pub named_desc: String,
}

#[derive(Debug, Clone)]
pub struct MojmapClass {
    pub named: String,
    pub obf: String,
    pub methods: Vec<MojmapMethod>,
    pub fields: Vec<MojmapField>,
}

/// Parsed Mojang ProGuard obfuscation mappings (`client_mappings.txt` / `server_mappings.txt`).
#[derive(Debug, Clone, Default)]
pub struct Mojmap {
    pub classes_by_obf: HashMap<String, MojmapClass>,
    pub named_to_obf: HashMap<String, String>,
}

impl Mojmap {
    /// Parses a ProGuard mapping file emitted by Mojang into `Mojmap`.
    pub fn parse(content: &str) -> Result<Self, String> {
        let mut classes_by_obf: HashMap<String, MojmapClass> = HashMap::new();
        let mut named_to_obf: HashMap<String, String> = HashMap::new();
        let mut current_obf: Option<String> = None;

        for raw_line in content.lines() {
            let trimmed = raw_line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }

            let is_indented = raw_line.starts_with(' ') || raw_line.starts_with('\t');
            if !is_indented {
                if let Some(body) = trimmed.strip_suffix(':') {
                    if let Some((named_raw, obf_raw)) = body.split_once(" -> ") {
                        let named = named_raw.trim().replace('.', "/");
                        let obf = obf_raw.trim().replace('.', "/");
                        named_to_obf.insert(named.clone(), obf.clone());
                        classes_by_obf.insert(
                            obf.clone(),
                            MojmapClass {
                                named,
                                obf: obf.clone(),
                                methods: Vec::new(),
                                fields: Vec::new(),
                            },
                        );
                        current_obf = Some(obf);
                    }
                }
                continue;
            }

            let Some(ref obf_owner) = current_obf else {
                continue;
            };
            let Some((left_raw, obf_member_raw)) = trimmed.split_once(" -> ") else {
                continue;
            };
            let obf_member = obf_member_raw.trim().to_string();

            // Strip optional leading line-number prefix: `start:end:return_type name(args)`
            let mut left = left_raw.trim();
            if let Some((maybe_start, rest1)) = left.split_once(':') {
                if maybe_start.chars().all(|c| c.is_ascii_digit()) {
                    if let Some((maybe_end, rest2)) = rest1.split_once(':') {
                        if maybe_end.chars().all(|c| c.is_ascii_digit()) {
                            left = rest2.trim();
                        }
                    }
                }
            }

            if let Some(open_paren) = left.find('(') {
                let close_paren = left
                    .rfind(')')
                    .ok_or_else(|| format!("Malformed Mojmap method line: {trimmed}"))?;
                let ret_and_name = left[..open_paren].trim();
                let args_str = left[open_paren + 1..close_paren].trim();
                let Some((ret_str, method_name)) = ret_and_name.rsplit_once(' ') else {
                    continue;
                };
                let ret_ty = JvmType::from_java_source_type(ret_str.trim())?;
                let mut desc = String::from("(");
                if !args_str.is_empty() {
                    for arg in args_str.split(',') {
                        let arg_ty = JvmType::from_java_source_type(arg.trim())?;
                        desc.push_str(&arg_ty.to_descriptor());
                    }
                }
                desc.push(')');
                desc.push_str(&ret_ty.to_descriptor());

                if let Some(cls) = classes_by_obf.get_mut(obf_owner) {
                    cls.methods.push(MojmapMethod {
                        named: method_name.trim().to_string(),
                        obf: obf_member,
                        named_desc: desc,
                    });
                }
            } else if let Some((field_ty_str, field_name)) = left.rsplit_once(' ') {
                let field_ty = JvmType::from_java_source_type(field_ty_str.trim())?;
                if let Some(cls) = classes_by_obf.get_mut(obf_owner) {
                    cls.fields.push(MojmapField {
                        named: field_name.trim().to_string(),
                        obf: obf_member,
                        named_desc: field_ty.to_descriptor(),
                    });
                }
            }
        }

        Ok(Self {
            classes_by_obf,
            named_to_obf,
        })
    }
}

/// Merges Mojang ProGuard mappings (`official -> named`) with Fabric Intermediary (`official -> intermediary`)
/// into a unified `TinyMappings` with namespaces `["intermediary", "named"]`.
pub struct MappingMerger;

impl MappingMerger {
    pub fn merge(mojmap: &Mojmap, intermediary: &TinyMappings) -> Result<TinyMappings, String> {
        let official_idx = intermediary
            .namespace_index("official")
            .unwrap_or(0);
        let inter_idx = intermediary
            .namespace_index("intermediary")
            .unwrap_or(1);

        // Build official -> intermediary class map for descriptor translation
        let mut official_to_inter = HashMap::new();
        for cls in &intermediary.classes {
            if let (Some(off), Some(inter)) = (cls.names.get(official_idx), cls.names.get(inter_idx)) {
                official_to_inter.insert(off.clone(), inter.clone());
            }
        }

        let mut merged_classes = Vec::with_capacity(intermediary.classes.len());

        for inter_cls in &intermediary.classes {
            let Some(off_cls) = inter_cls.names.get(official_idx) else {
                continue;
            };
            let Some(inter_name) = inter_cls.names.get(inter_idx) else {
                continue;
            };

            let moj_cls = mojmap.classes_by_obf.get(off_cls);
            let named_cls = moj_cls
                .map(|c| c.named.clone())
                .unwrap_or_else(|| inter_name.clone());

            let mut merged_methods = Vec::new();
            for m in &inter_cls.methods {
                let Some(m_off) = m.names.get(official_idx) else {
                    continue;
                };
                let Some(m_inter) = m.names.get(inter_idx) else {
                    continue;
                };
                let m_inter_desc = remap_descriptor(&m.desc, &official_to_inter);

                let m_named = moj_cls
                    .and_then(|mc| {
                        mc.methods.iter().find(|mm| {
                            if mm.obf != *m_off {
                                return false;
                            }
                            let obf_desc = remap_descriptor(&mm.named_desc, &mojmap.named_to_obf);
                            obf_desc == m.desc
                        })
                    })
                    .map(|mm| mm.named.clone())
                    .unwrap_or_else(|| m_inter.clone());

                merged_methods.push(MethodMapping {
                    desc: m_inter_desc,
                    names: vec![m_inter.clone(), m_named],
                });
            }

            let mut merged_fields = Vec::new();
            for f in &inter_cls.fields {
                let Some(f_off) = f.names.get(official_idx) else {
                    continue;
                };
                let Some(f_inter) = f.names.get(inter_idx) else {
                    continue;
                };
                let f_inter_desc = remap_descriptor(&f.desc, &official_to_inter);

                let f_named = moj_cls
                    .and_then(|mc| mc.fields.iter().find(|mf| mf.obf == *f_off))
                    .map(|mf| mf.named.clone())
                    .unwrap_or_else(|| f_inter.clone());

                merged_fields.push(FieldMapping {
                    desc: f_inter_desc,
                    names: vec![f_inter.clone(), f_named],
                });
            }

            merged_classes.push(ClassMapping {
                names: vec![inter_name.clone(), named_cls],
                methods: merged_methods,
                fields: merged_fields,
            });
        }

        let mut tiny = TinyMappings {
            namespaces: vec!["intermediary".to_string(), "named".to_string()],
            classes: merged_classes,
            class_map: HashMap::new(),
            rev_class_map: HashMap::new(),
        };
        tiny.rebuild_indices(0, 1);
        Ok(tiny)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merges_mojmap_and_intermediary() {
        let moj_src = "\
net.minecraft.world.item.Item -> dcv:
    12:15:java.lang.String getDescriptionId() -> a
    int maxStackSize -> b
";
        let inter_src = "\
tiny\t2\t0\tofficial\tintermediary
c\tdcv\tnet/minecraft/class_1792
\tm\t()Ljava/lang/String;\ta\tmethod_7876
\tf\tI\tb\tfield_8012
";
        let moj = Mojmap::parse(moj_src).unwrap();
        let inter = TinyMappings::parse(inter_src).unwrap();
        let merged = MappingMerger::merge(&moj, &inter).unwrap();

        assert_eq!(
            merged.class_map.get("net/minecraft/world/item/Item").map(String::as_str),
            Some("net/minecraft/class_1792")
        );
        assert_eq!(merged.classes[0].methods[0].names, vec!["method_7876", "getDescriptionId"]);
        assert_eq!(merged.classes[0].fields[0].names, vec!["field_8012", "maxStackSize"]);
    }
}
