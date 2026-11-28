//! JVM type and method descriptor parsers and class remappers.

use std::collections::HashMap;
use std::fmt;

/// Represents any JVM field, parameter, or return type parsed from a JVM descriptor.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum JvmType {
    Void,
    Boolean,
    Byte,
    Char,
    Short,
    Int,
    Long,
    Float,
    Double,
    Object(String),
    Array(Box<JvmType>),
}

impl JvmType {
    /// Returns the number of JVM local variable / operand stack slots required by this type.
    pub fn slot_size(&self) -> u16 {
        match self {
            JvmType::Void => 0,
            JvmType::Long | JvmType::Double => 2,
            _ => 1,
        }
    }

    /// Returns true if this type is a reference type (`Object` or `Array`).
    pub fn is_reference(&self) -> bool {
        matches!(self, JvmType::Object(_) | JvmType::Array(_))
    }

    /// Formats this type as a JVM descriptor string (e.g. `I`, `Ljava/lang/String;`, `[B`).
    pub fn to_descriptor(&self) -> String {
        match self {
            JvmType::Void => "V".to_string(),
            JvmType::Boolean => "Z".to_string(),
            JvmType::Byte => "B".to_string(),
            JvmType::Char => "C".to_string(),
            JvmType::Short => "S".to_string(),
            JvmType::Int => "I".to_string(),
            JvmType::Long => "J".to_string(),
            JvmType::Float => "F".to_string(),
            JvmType::Double => "D".to_string(),
            JvmType::Object(internal) => format!("L{};", internal.replace('.', "/")),
            JvmType::Array(elem) => format!("[{}", elem.to_descriptor()),
        }
    }

    /// Returns the boxed JVM internal class name for primitive types, or internal name for references.
    pub fn boxed_internal_name(&self) -> String {
        match self {
            JvmType::Void => "java/lang/Void".to_string(),
            JvmType::Boolean => "java/lang/Boolean".to_string(),
            JvmType::Byte => "java/lang/Byte".to_string(),
            JvmType::Char => "java/lang/Character".to_string(),
            JvmType::Short => "java/lang/Short".to_string(),
            JvmType::Int => "java/lang/Integer".to_string(),
            JvmType::Long => "java/lang/Long".to_string(),
            JvmType::Float => "java/lang/Float".to_string(),
            JvmType::Double => "java/lang/Double".to_string(),
            JvmType::Object(internal) => internal.replace('.', "/"),
            JvmType::Array(_) => self.to_descriptor(),
        }
    }

    /// Remaps object class names using the provided internal class name lookup map.
    pub fn remap(&self, class_map: &HashMap<String, String>) -> Self {
        match self {
            JvmType::Object(internal) => {
                let norm = internal.replace('.', "/");
                let mapped = class_map.get(&norm).cloned().unwrap_or(norm);
                JvmType::Object(mapped)
            }
            JvmType::Array(inner) => JvmType::Array(Box::new(inner.remap(class_map))),
            other => other.clone(),
        }
    }

    /// Parses a single `JvmType` starting at the beginning of `input`, returning `(type, rest)`.
    pub fn parse_prefix(input: &str) -> Result<(Self, &str), String> {
        let mut chars = input.char_indices();
        let (_, first) = chars
            .next()
            .ok_or_else(|| "Empty JVM type descriptor".to_string())?;
        match first {
            'V' => Ok((JvmType::Void, &input[1..])),
            'Z' => Ok((JvmType::Boolean, &input[1..])),
            'B' => Ok((JvmType::Byte, &input[1..])),
            'C' => Ok((JvmType::Char, &input[1..])),
            'S' => Ok((JvmType::Short, &input[1..])),
            'I' => Ok((JvmType::Int, &input[1..])),
            'J' => Ok((JvmType::Long, &input[1..])),
            'F' => Ok((JvmType::Float, &input[1..])),
            'D' => Ok((JvmType::Double, &input[1..])),
            'L' => {
                let semi = input
                    .find(';')
                    .ok_or_else(|| format!("Unterminated object descriptor: {input}"))?;
                let internal = input[1..semi].to_string();
                Ok((JvmType::Object(internal), &input[semi + 1..]))
            }
            '[' => {
                let (elem, rest) = Self::parse_prefix(&input[1..])?;
                Ok((JvmType::Array(Box::new(elem)), rest))
            }
            other => Err(format!("Unexpected JVM descriptor char '{other}' in '{input}'")),
        }
    }

    /// Parses an entire field/type descriptor string.
    pub fn parse(input: &str) -> Result<Self, String> {
        let (ty, rest) = Self::parse_prefix(input)?;
        if !rest.is_empty() {
            return Err(format!("Trailing characters '{rest}' in descriptor '{input}'"));
        }
        Ok(ty)
    }

    /// Converts a Java source type name (e.g. `"int"`, `"java.lang.String"`, `"byte[]"`) to `JvmType`.
    pub fn from_java_source_type(raw: &str) -> Result<Self, String> {
        let mut trimmed = raw.trim();
        let mut array_dims = 0usize;
        while let Some(prefix) = trimmed.strip_suffix("[]") {
            array_dims += 1;
            trimmed = prefix.trim();
        }
        let base = match trimmed {
            "void" => JvmType::Void,
            "boolean" => JvmType::Boolean,
            "byte" => JvmType::Byte,
            "char" => JvmType::Char,
            "short" => JvmType::Short,
            "int" => JvmType::Int,
            "long" => JvmType::Long,
            "float" => JvmType::Float,
            "double" => JvmType::Double,
            other => {
                if other.is_empty() {
                    return Err("Empty Java type name".to_string());
                }
                JvmType::Object(other.replace('.', "/"))
            }
        };
        let mut ty = base;
        for _ in 0..array_dims {
            ty = JvmType::Array(Box::new(ty));
        }
        Ok(ty)
    }
}

impl fmt::Display for JvmType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_descriptor())
    }
}

/// Represents a parsed JVM method descriptor `(params...)return_type`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct MethodDescriptor {
    pub params: Vec<JvmType>,
    pub return_type: JvmType,
}

impl MethodDescriptor {
    /// Parses a JVM method descriptor such as `(ILjava/lang/String;)Z`.
    pub fn parse(desc: &str) -> Result<Self, String> {
        let after_open = desc
            .strip_prefix('(')
            .ok_or_else(|| format!("Method descriptor must start with '(': {desc}"))?;
        let close_idx = after_open
            .find(')')
            .ok_or_else(|| format!("Method descriptor missing ')': {desc}"))?;
        let mut params_str = &after_open[..close_idx];
        let ret_str = &after_open[close_idx + 1..];

        let mut params = Vec::new();
        while !params_str.is_empty() {
            let (param, rest) = JvmType::parse_prefix(params_str)?;
            if param == JvmType::Void {
                return Err(format!("Method parameter cannot be void in '{desc}'"));
            }
            params.push(param);
            params_str = rest;
        }

        let return_type = JvmType::parse(ret_str)?;
        Ok(Self { params, return_type })
    }

    /// Formats the descriptor back to JVM notation.
    pub fn to_descriptor(&self) -> String {
        let mut out = String::from("(");
        for p in &self.params {
            out.push_str(&p.to_descriptor());
        }
        out.push(')');
        out.push_str(&self.return_type.to_descriptor());
        out
    }

    /// Total JVM local variable slots occupied by parameters (excluding `this`).
    pub fn param_slots(&self) -> u16 {
        self.params.iter().map(|p| p.slot_size()).sum()
    }

    /// Remaps all class references inside parameter and return types.
    pub fn remap(&self, class_map: &HashMap<String, String>) -> Self {
        Self {
            params: self.params.iter().map(|p| p.remap(class_map)).collect(),
            return_type: self.return_type.remap(class_map),
        }
    }
}

/// Remaps any JVM field or method descriptor string using `class_map`.
pub fn remap_descriptor(desc: &str, class_map: &HashMap<String, String>) -> String {
    if class_map.is_empty() {
        return desc.to_string();
    }
    if desc.starts_with('(') {
        MethodDescriptor::parse(desc)
            .map(|m| m.remap(class_map).to_descriptor())
            .unwrap_or_else(|_| desc.to_string())
    } else {
        JvmType::parse(desc)
            .map(|t| t.remap(class_map).to_descriptor())
            .unwrap_or_else(|_| desc.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_remaps_method_descriptor() {
        let desc = "(I[Ljava/lang/String;DLnet/minecraft/world/item/Item;)Lnet/minecraft/resources/Identifier;";
        let parsed = MethodDescriptor::parse(desc).unwrap();
        assert_eq!(parsed.params.len(), 4);
        assert_eq!(parsed.param_slots(), 5);
        assert_eq!(parsed.to_descriptor(), desc);

        let mut map = HashMap::new();
        map.insert(
            "net/minecraft/world/item/Item".to_string(),
            "net/minecraft/class_1792".to_string(),
        );
        map.insert(
            "net/minecraft/resources/Identifier".to_string(),
            "net/minecraft/class_2960".to_string(),
        );
        let remapped = remap_descriptor(desc, &map);
        assert_eq!(
            remapped,
            "(I[Ljava/lang/String;DLnet/minecraft/class_1792;)Lnet/minecraft/class_2960;"
        );
    }
}
