//! Fabric Access Widener (`accessWidener v2`) parser and Intermediary remapper.

use crate::descriptor::remap_descriptor;
use crate::tiny::TinyMappings;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AccessWidenerKind {
    Accessible,
    Extendable,
    Mutable,
}

impl AccessWidenerKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            AccessWidenerKind::Accessible => "accessible",
            AccessWidenerKind::Extendable => "extendable",
            AccessWidenerKind::Mutable => "mutable",
        }
    }

    pub fn parse(s: &str) -> Result<Self, String> {
        match s {
            "accessible" => Ok(AccessWidenerKind::Accessible),
            "extendable" => Ok(AccessWidenerKind::Extendable),
            "mutable" => Ok(AccessWidenerKind::Mutable),
            other => Err(format!("Unknown access widener access kind '{other}'")),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AccessWidenerEntry {
    Class {
        access: AccessWidenerKind,
        class_name: String,
    },
    Method {
        access: AccessWidenerKind,
        owner: String,
        name: String,
        descriptor: String,
    },
    Field {
        access: AccessWidenerKind,
        owner: String,
        name: String,
        descriptor: String,
    },
}

/// Fabric Access Widener (`accessWidener v2 <namespace>`) representation and remapper.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccessWidener {
    pub version: String,
    pub namespace: String,
    pub entries: Vec<AccessWidenerEntry>,
}

impl AccessWidener {
    pub fn new(namespace: impl Into<String>) -> Self {
        Self {
            version: "v2".to_string(),
            namespace: namespace.into(),
            entries: Vec::new(),
        }
    }

    /// Parses an `.accesswidener` file.
    pub fn parse(content: &str) -> Result<Self, String> {
        let mut lines = content
            .lines()
            .map(|l| l.split('#').next().unwrap_or("").trim())
            .filter(|l| !l.is_empty());

        let header = lines
            .next()
            .ok_or_else(|| "Empty access widener file".to_string())?;
        let parts: Vec<&str> = header.split_whitespace().collect();
        if parts.len() != 3 || parts[0] != "accessWidener" {
            return Err(format!("Invalid accessWidener header: '{header}'"));
        }

        let mut aw = Self {
            version: parts[1].to_string(),
            namespace: parts[2].to_string(),
            entries: Vec::new(),
        };

        for line in lines {
            let tokens: Vec<&str> = line.split_whitespace().collect();
            if tokens.len() < 3 {
                return Err(format!("Invalid accessWidener line: '{line}'"));
            }
            let access = AccessWidenerKind::parse(tokens[0])?;
            match tokens[1] {
                "class" => {
                    aw.entries.push(AccessWidenerEntry::Class {
                        access,
                        class_name: tokens[2].replace('.', "/"),
                    });
                }
                "method" if tokens.len() >= 5 => {
                    aw.entries.push(AccessWidenerEntry::Method {
                        access,
                        owner: tokens[2].replace('.', "/"),
                        name: tokens[3].to_string(),
                        descriptor: tokens[4].to_string(),
                    });
                }
                "field" if tokens.len() >= 5 => {
                    aw.entries.push(AccessWidenerEntry::Field {
                        access,
                        owner: tokens[2].replace('.', "/"),
                        name: tokens[3].to_string(),
                        descriptor: tokens[4].to_string(),
                    });
                }
                other => return Err(format!("Invalid accessWidener target '{other}' in '{line}'")),
            }
        }

        Ok(aw)
    }

    /// Remaps entries from `"named"` to `"intermediary"` using `mappings` (or leaves as-is if already matching).
    pub fn remap_to_intermediary(&self, mappings: &TinyMappings) -> Self {
        if self.namespace == "intermediary" {
            return self.clone();
        }
        let mut out = Self::new("intermediary");
        out.version = self.version.clone();

        for entry in &self.entries {
            match entry {
                AccessWidenerEntry::Class { access, class_name } => {
                    let mapped = mappings
                        .class_map
                        .get(class_name)
                        .cloned()
                        .unwrap_or_else(|| class_name.clone());
                    out.entries.push(AccessWidenerEntry::Class {
                        access: access.clone(),
                        class_name: mapped,
                    });
                }
                AccessWidenerEntry::Method {
                    access,
                    owner,
                    name,
                    descriptor,
                } => {
                    let mapped_owner = mappings
                        .class_map
                        .get(owner)
                        .cloned()
                        .unwrap_or_else(|| owner.clone());
                    let mapped_desc = remap_descriptor(descriptor, &mappings.class_map);
                    let mapped_name = mappings
                        .classes
                        .iter()
                        .find(|c| c.names.get(1) == Some(owner) || c.names.first() == Some(&mapped_owner))
                        .and_then(|c| {
                            c.methods
                                .iter()
                                .find(|m| {
                                    m.names.get(1) == Some(name)
                                        && (m.desc == mapped_desc || m.desc == *descriptor)
                                })
                                .and_then(|m| m.names.first().cloned())
                        })
                        .unwrap_or_else(|| name.clone());
                    out.entries.push(AccessWidenerEntry::Method {
                        access: access.clone(),
                        owner: mapped_owner,
                        name: mapped_name,
                        descriptor: mapped_desc,
                    });
                }
                AccessWidenerEntry::Field {
                    access,
                    owner,
                    name,
                    descriptor,
                } => {
                    let mapped_owner = mappings
                        .class_map
                        .get(owner)
                        .cloned()
                        .unwrap_or_else(|| owner.clone());
                    let mapped_desc = remap_descriptor(descriptor, &mappings.class_map);
                    let mapped_name = mappings
                        .classes
                        .iter()
                        .find(|c| c.names.get(1) == Some(owner) || c.names.first() == Some(&mapped_owner))
                        .and_then(|c| {
                            c.fields
                                .iter()
                                .find(|f| f.names.get(1) == Some(name))
                                .and_then(|f| f.names.first().cloned())
                        })
                        .unwrap_or_else(|| name.clone());
                    out.entries.push(AccessWidenerEntry::Field {
                        access: access.clone(),
                        owner: mapped_owner,
                        name: mapped_name,
                        descriptor: mapped_desc,
                    });
                }
            }
        }

        out
    }

    /// Formats the access widener back to standard Fabric `.accesswidener` v2 text.
    pub fn serialize(&self) -> String {
        let mut out = format!("accessWidener\t{}\t{}\n", self.version, self.namespace);
        for entry in &self.entries {
            match entry {
                AccessWidenerEntry::Class { access, class_name } => {
                    out.push_str(&format!("{}\tclass\t{}\n", access.as_str(), class_name));
                }
                AccessWidenerEntry::Method {
                    access,
                    owner,
                    name,
                    descriptor,
                } => {
                    out.push_str(&format!(
                        "{}\tmethod\t{}\t{}\t{}\n",
                        access.as_str(),
                        owner,
                        name,
                        descriptor
                    ));
                }
                AccessWidenerEntry::Field {
                    access,
                    owner,
                    name,
                    descriptor,
                } => {
                    out.push_str(&format!(
                        "{}\tfield\t{}\t{}\t{}\n",
                        access.as_str(),
                        owner,
                        name,
                        descriptor
                    ));
                }
            }
        }
        out
    }
}
