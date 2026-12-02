//! Tiny v1 and Tiny v2 mapping table parser, lookup index, and serializer.

use std::collections::HashMap;

use crate::descriptor::remap_descriptor;

/// Mapping entry for a single Java class across Tiny mapping namespaces.
#[derive(Debug, Clone, Default)]
pub struct ClassMapping {
    pub names: Vec<String>,
    pub methods: Vec<MethodMapping>,
    pub fields: Vec<FieldMapping>,
}

/// Mapping entry for a method within a class.
#[derive(Debug, Clone, Default)]
pub struct MethodMapping {
    pub desc: String,
    pub names: Vec<String>,
}

/// Mapping entry for a field within a class.
#[derive(Debug, Clone, Default)]
pub struct FieldMapping {
    pub desc: String,
    pub names: Vec<String>,
}

/// Parsed Tiny v1 or Tiny v2 mapping table with forward and reverse lookup indices.
#[derive(Debug, Clone, Default)]
pub struct TinyMappings {
    pub namespaces: Vec<String>,
    pub classes: Vec<ClassMapping>,
    pub class_map: HashMap<String, String>,
    pub rev_class_map: HashMap<String, String>,
}

impl TinyMappings {
    /// Parses Tiny v2 (`tiny\t2\t0\t...`) or Tiny v1 (`v1\t...`) mappings from text.
    pub fn parse(content: &str) -> Result<Self, String> {
        let mut lines = content.lines().filter(|l| !l.trim().is_empty());
        let header = lines.next().ok_or_else(|| "Empty Tiny mapping file".to_string())?;
        let header_parts: Vec<&str> = header.split('\t').collect();
        if header_parts.is_empty() {
            return Err("Invalid Tiny mapping header".to_string());
        }

        match header_parts[0] {
            "tiny" => Self::parse_v2(&header_parts, lines),
            "v1" => Self::parse_v1(&header_parts, lines),
            other => Err(format!("Unsupported Tiny mapping header '{other}'")),
        }
    }

    fn parse_v2<'a>(
        header_parts: &[&str],
        lines: impl Iterator<Item = &'a str>,
    ) -> Result<Self, String> {
        if header_parts.len() < 4 || header_parts[1] != "2" {
            return Err(format!("Invalid Tiny v2 header: {:?}", header_parts));
        }
        let namespaces: Vec<String> = header_parts[3..].iter().map(|s| s.to_string()).collect();
        let mut classes: Vec<ClassMapping> = Vec::new();
        let mut current_class: Option<ClassMapping> = None;

        for line in lines {
            if let Some(rest) = line.strip_prefix('\t') {
                if rest.starts_with('\t') {
                    // Comment or parameter sub-entry (level >= 2), ignored for binary lookup.
                    continue;
                }
                let parts: Vec<&str> = rest.split('\t').collect();
                if let Some(cls) = current_class.as_mut() {
                    match parts.first().copied() {
                        Some("m") if parts.len() >= 3 => {
                            let desc = parts[1].to_string();
                            let names = parts[2..].iter().map(|s| s.to_string()).collect();
                            cls.methods.push(MethodMapping { desc, names });
                        }
                        Some("f") if parts.len() >= 3 => {
                            let desc = parts[1].to_string();
                            let names = parts[2..].iter().map(|s| s.to_string()).collect();
                            cls.fields.push(FieldMapping { desc, names });
                        }
                        _ => {}
                    }
                }
            } else {
                let parts: Vec<&str> = line.split('\t').collect();
                if parts.first().copied() == Some("c") && parts.len() >= 2 {
                    if let Some(prev) = current_class.take() {
                        classes.push(prev);
                    }
                    let names = parts[1..].iter().map(|s| s.to_string()).collect();
                    current_class = Some(ClassMapping {
                        names,
                        methods: Vec::new(),
                        fields: Vec::new(),
                    });
                }
            }
        }
        if let Some(last) = current_class {
            classes.push(last);
        }

        let mut tiny = Self {
            namespaces,
            classes,
            class_map: HashMap::new(),
            rev_class_map: HashMap::new(),
        };
        tiny.rebuild_indices(0, 1);
        Ok(tiny)
    }

    fn parse_v1<'a>(
        header_parts: &[&str],
        lines: impl Iterator<Item = &'a str>,
    ) -> Result<Self, String> {
        if header_parts.len() < 3 {
            return Err(format!("Invalid Tiny v1 header: {:?}", header_parts));
        }
        let namespaces: Vec<String> = header_parts[1..].iter().map(|s| s.to_string()).collect();
        let mut class_order: Vec<String> = Vec::new();
        let mut by_primary: HashMap<String, ClassMapping> = HashMap::new();

        for line in lines {
            if line.starts_with('#') {
                continue;
            }
            let parts: Vec<&str> = line.split('\t').collect();
            match parts.first().copied() {
                Some("CLASS") if parts.len() >= 3 => {
                    let key = parts[1].to_string();
                    let names: Vec<String> = parts[1..].iter().map(|s| s.to_string()).collect();
                    class_order.push(key.clone());
                    by_primary.insert(
                        key,
                        ClassMapping {
                            names,
                            methods: Vec::new(),
                            fields: Vec::new(),
                        },
                    );
                }
                Some("METHOD") if parts.len() >= 5 => {
                    let owner = parts[1];
                    let desc = parts[2].to_string();
                    let names = parts[3..].iter().map(|s| s.to_string()).collect();
                    if let Some(cls) = by_primary.get_mut(owner) {
                        cls.methods.push(MethodMapping { desc, names });
                    }
                }
                Some("FIELD") if parts.len() >= 5 => {
                    let owner = parts[1];
                    let desc = parts[2].to_string();
                    let names = parts[3..].iter().map(|s| s.to_string()).collect();
                    if let Some(cls) = by_primary.get_mut(owner) {
                        cls.fields.push(FieldMapping { desc, names });
                    }
                }
                _ => {}
            }
        }

        let classes = class_order
            .into_iter()
            .filter_map(|k| by_primary.remove(&k))
            .collect();

        let mut tiny = Self {
            namespaces,
            classes,
            class_map: HashMap::new(),
            rev_class_map: HashMap::new(),
        };
        tiny.rebuild_indices(0, 1);
        Ok(tiny)
    }

    /// Rebuilds `class_map` (`ns[named_idx] -> ns[inter_idx]`) and `rev_class_map` (`inter -> named`).
    pub fn rebuild_indices(&mut self, inter_idx: usize, named_idx: usize) {
        self.class_map.clear();
        self.rev_class_map.clear();
        for cls in &self.classes {
            if let (Some(inter), Some(named)) = (cls.names.get(inter_idx), cls.names.get(named_idx)) {
                self.class_map.insert(named.clone(), inter.clone());
                self.rev_class_map.insert(inter.clone(), named.clone());
            }
        }
    }

    /// Finds the index of a namespace by name.
    pub fn namespace_index(&self, ns: &str) -> Option<usize> {
        self.namespaces.iter().position(|n| n == ns)
    }

    /// Translates all descriptors and names into a clean two-namespace `TinyMappings` (`[from_ns, to_ns]`).
    pub fn project_namespaces(&self, from_ns: &str, to_ns: &str) -> Result<Self, String> {
        let from_idx = self
            .namespace_index(from_ns)
            .ok_or_else(|| format!("Namespace '{from_ns}' not found in {:?}", self.namespaces))?;
        let to_idx = self
            .namespace_index(to_ns)
            .ok_or_else(|| format!("Namespace '{to_ns}' not found in {:?}", self.namespaces))?;

        let mut base_to_from = HashMap::new();
        for cls in &self.classes {
            if let (Some(base), Some(from)) = (cls.names.first(), cls.names.get(from_idx)) {
                base_to_from.insert(base.clone(), from.clone());
            }
        }

        let classes = self
            .classes
            .iter()
            .filter_map(|cls| {
                let from_name = cls.names.get(from_idx)?.clone();
                let to_name = cls.names.get(to_idx)?.clone();
                let methods = cls
                    .methods
                    .iter()
                    .filter_map(|m| {
                        let m_from = m.names.get(from_idx)?.clone();
                        let m_to = m.names.get(to_idx)?.clone();
                        Some(MethodMapping {
                            desc: remap_descriptor(&m.desc, &base_to_from),
                            names: vec![m_from, m_to],
                        })
                    })
                    .collect();
                let fields = cls
                    .fields
                    .iter()
                    .filter_map(|f| {
                        let f_from = f.names.get(from_idx)?.clone();
                        let f_to = f.names.get(to_idx)?.clone();
                        Some(FieldMapping {
                            desc: remap_descriptor(&f.desc, &base_to_from),
                            names: vec![f_from, f_to],
                        })
                    })
                    .collect();
                Some(ClassMapping {
                    names: vec![from_name, to_name],
                    methods,
                    fields,
                })
            })
            .collect();

        let mut out = Self {
            namespaces: vec![from_ns.to_string(), to_ns.to_string()],
            classes,
            class_map: HashMap::new(),
            rev_class_map: HashMap::new(),
        };
        out.rebuild_indices(0, 1);
        Ok(out)
    }

    /// Serializes this mapping table back into standard Tiny v2 format.
    pub fn to_tiny_v2(&self) -> String {
        let mut out = String::from("tiny\t2\t0");
        for ns in &self.namespaces {
            out.push('\t');
            out.push_str(ns);
        }
        out.push('\n');
        for cls in &self.classes {
            out.push('c');
            for name in &cls.names {
                out.push('\t');
                out.push_str(name);
            }
            out.push('\n');
            for m in &cls.methods {
                out.push_str("\tm\t");
                out.push_str(&m.desc);
                for name in &m.names {
                    out.push('\t');
                    out.push_str(name);
                }
                out.push('\n');
            }
            for f in &cls.fields {
                out.push_str("\tf\t");
                out.push_str(&f.desc);
                for name in &f.names {
                    out.push('\t');
                    out.push_str(name);
                }
                out.push('\n');
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_tiny_v2_and_serializes() {
        let src = "tiny\t2\t0\tintermediary\tnamed\nc\tnet/minecraft/class_1792\tnet/minecraft/world/item/Item\n\tm\t()Ljava/lang/String;\tmethod_7876\tgetDescriptionId\n\tf\tI\tfield_8012\tmaxStackSize\n";
        let parsed = TinyMappings::parse(src).unwrap();
        assert_eq!(parsed.namespaces, vec!["intermediary", "named"]);
        assert_eq!(parsed.classes.len(), 1);
        assert_eq!(
            parsed.class_map.get("net/minecraft/world/item/Item").map(String::as_str),
            Some("net/minecraft/class_1792")
        );
        assert_eq!(parsed.to_tiny_v2(), src);
    }
}
