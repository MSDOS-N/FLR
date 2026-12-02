//! Reusable `.flridx` query, fuzzy search, and validation helpers shared by `fabric-rs-macros` and FLR Studio IDE.

use std::collections::{HashSet, VecDeque};

use crate::index::{ClassEntry, FieldEntry, MethodEntry, SdkIndex};

/// Computes the Levenshtein edit distance between two strings.
pub fn levenshtein(a: &str, b: &str) -> usize {
    let a_chars: Vec<char> = a.chars().collect();
    let b_chars: Vec<char> = b.chars().collect();
    let (n, m) = (a_chars.len(), b_chars.len());
    if n == 0 {
        return m;
    }
    if m == 0 {
        return n;
    }
    let mut prev: Vec<usize> = (0..=m).collect();
    let mut curr = vec![0usize; m + 1];
    for (i, &ca) in a_chars.iter().enumerate() {
        curr[0] = i + 1;
        for (j, &cb) in b_chars.iter().enumerate() {
            let cost = usize::from(ca != cb);
            curr[j + 1] = (prev[j + 1] + 1).min(curr[j] + 1).min(prev[j] + cost);
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    prev[m]
}

/// Suggests up to `limit` candidate identifiers similar to `needle` using substring + Levenshtein ranking.
pub fn suggest_similar<'a>(
    needle: &str,
    candidates: impl IntoIterator<Item = &'a str>,
    limit: usize,
) -> Vec<String> {
    let needle_low = needle.to_ascii_lowercase();
    let short_needle = needle_low.rsplit(['/', '.']).next().unwrap_or(&needle_low);
    let max_dist = (short_needle.len() / 2).clamp(3, 8);
    let mut scored: Vec<(usize, String)> = Vec::new();
    let mut seen = HashSet::new();

    for cand in candidates {
        if !seen.insert(cand) {
            continue;
        }
        let cand_low = cand.to_ascii_lowercase();
        let short_cand = cand_low.rsplit(['/', '.']).next().unwrap_or(&cand_low);
        if short_cand.contains(short_needle) || short_needle.contains(short_cand) {
            scored.push((0, cand.to_string()));
            continue;
        }
        let dist = levenshtein(short_needle, short_cand);
        if dist <= max_dist {
            scored.push((dist + 1, cand.to_string()));
        }
    }
    scored.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    scored.into_iter().take(limit).map(|(_, s)| s).collect()
}

/// Returns true if `internal` looks like a Minecraft, Mojang, or Fabric class path.
pub fn is_mc_or_fabric_class(internal: &str) -> bool {
    let norm = internal.replace('.', "/");
    norm.starts_with("net/minecraft/")
        || norm.starts_with("com/mojang/")
        || norm.starts_with("net/fabricmc/")
}

/// Searches classes in `SdkIndex` by substring / simple-name match (case-insensitive), sorted by relevance.
pub fn search_classes<'a>(idx: &'a SdkIndex, query: &str, limit: usize) -> Vec<&'a ClassEntry> {
    let q = query.trim().replace('.', "/").to_ascii_lowercase();
    if q.is_empty() {
        return idx.classes.values().take(limit).collect();
    }

    let mut ranked: Vec<(u8, &'a ClassEntry)> = Vec::new();
    for cls in idx.classes.values() {
        let full_low = cls.name.to_ascii_lowercase();
        let rt_low = cls.runtime_name.to_ascii_lowercase();
        let simple_low = full_low.rsplit(['/', '$']).next().unwrap_or(&full_low);
        if simple_low == q || full_low == q || rt_low == q {
            ranked.push((0, cls));
        } else if simple_low.starts_with(&q) {
            ranked.push((1, cls));
        } else if full_low.contains(&q) || rt_low.contains(&q) {
            ranked.push((2, cls));
        }
    }
    ranked.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.name.cmp(&b.1.name)));
    ranked.into_iter().take(limit).map(|(_, c)| c).collect()
}

/// Collects all methods across a class and its superclass/interface hierarchy, optionally filtered by prefix.
pub fn collect_hierarchy_methods<'a>(
    idx: &'a SdkIndex,
    owner: &str,
    prefix: &str,
    limit: usize,
) -> Vec<(&'a ClassEntry, &'a MethodEntry)> {
    let p_low = prefix.trim().to_ascii_lowercase();
    let mut out = Vec::new();
    let mut queue = VecDeque::from([owner.replace('.', "/")]);
    let mut visited = HashSet::new();

    while let Some(curr) = queue.pop_front() {
        if !visited.insert(curr.clone()) {
            continue;
        }
        if let Some(cls) = idx.find_class(&curr) {
            for m in &cls.methods {
                if p_low.is_empty()
                    || m.name.to_ascii_lowercase().contains(&p_low)
                    || m.runtime_name.to_ascii_lowercase().contains(&p_low)
                {
                    out.push((cls, m));
                    if out.len() >= limit {
                        return out;
                    }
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
    out
}

/// Collects all fields across a class and its superclass/interface hierarchy, optionally filtered by prefix.
pub fn collect_hierarchy_fields<'a>(
    idx: &'a SdkIndex,
    owner: &str,
    prefix: &str,
    limit: usize,
) -> Vec<(&'a ClassEntry, &'a FieldEntry)> {
    let p_low = prefix.trim().to_ascii_lowercase();
    let mut out = Vec::new();
    let mut queue = VecDeque::from([owner.replace('.', "/")]);
    let mut visited = HashSet::new();

    while let Some(curr) = queue.pop_front() {
        if !visited.insert(curr.clone()) {
            continue;
        }
        if let Some(cls) = idx.find_class(&curr) {
            for f in &cls.fields {
                if p_low.is_empty()
                    || f.name.to_ascii_lowercase().contains(&p_low)
                    || f.runtime_name.to_ascii_lowercase().contains(&p_low)
                {
                    out.push((cls, f));
                    if out.len() >= limit {
                        return out;
                    }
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
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::index::{ClassEntry, FieldEntry, MethodEntry, SdkIndex, SourceOrigin};

    fn sample_index() -> SdkIndex {
        let mut idx = SdkIndex::new("26.3", "0.20.1", "0.167.0+26.3", false, 65);
        idx.classes.insert(
            "net/minecraft/world/level/block/Block".into(),
            ClassEntry {
                name: "net/minecraft/world/level/block/Block".into(),
                runtime_name: "net/minecraft/world/level/block/Block".into(),
                super_name: Some("net/minecraft/world/level/block/state/BlockBehaviour".into()),
                interfaces: vec![],
                access_flags: 0x0021,
                methods: vec![MethodEntry {
                    name: "defaultBlockState".into(),
                    runtime_name: "defaultBlockState".into(),
                    descriptor: "()Lnet/minecraft/world/level/block/state/BlockState;".into(),
                    runtime_descriptor: "()Lnet/minecraft/world/level/block/state/BlockState;".into(),
                    access_flags: 0x0001,
                    signature: None,
                }],
                fields: vec![FieldEntry {
                    name: "CODEC".into(),
                    runtime_name: "CODEC".into(),
                    descriptor: "Lcom/mojang/serialization/MapCodec;".into(),
                    runtime_descriptor: "Lcom/mojang/serialization/MapCodec;".into(),
                    access_flags: 0x0019,
                }],
                origin: SourceOrigin::Minecraft,
            },
        );
        idx.classes.insert(
            "net/minecraft/world/level/block/state/BlockBehaviour".into(),
            ClassEntry {
                name: "net/minecraft/world/level/block/state/BlockBehaviour".into(),
                runtime_name: "net/minecraft/world/level/block/state/BlockBehaviour".into(),
                super_name: None,
                interfaces: vec![],
                access_flags: 0x0421,
                methods: vec![MethodEntry {
                    name: "useWithoutItem".into(),
                    runtime_name: "useWithoutItem".into(),
                    descriptor: "()Lnet/minecraft/world/InteractionResult;".into(),
                    runtime_descriptor: "()Lnet/minecraft/world/InteractionResult;".into(),
                    access_flags: 0x0004,
                    signature: None,
                }],
                fields: vec![],
                origin: SourceOrigin::Minecraft,
            },
        );
        idx
    }

    #[test]
    fn searches_classes_and_hierarchy_members() {
        let idx = sample_index();
        let hits = search_classes(&idx, "Block", 10);
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].name, "net/minecraft/world/level/block/Block");

        let methods = collect_hierarchy_methods(&idx, "net.minecraft.world.level.block.Block", "use", 10);
        assert_eq!(methods.len(), 1);
        assert_eq!(methods[0].1.name, "useWithoutItem");

        let fields = collect_hierarchy_fields(&idx, "net.minecraft.world.level.block.Block", "", 10);
        assert_eq!(fields.len(), 1);
        assert_eq!(fields[0].1.name, "CODEC");

        let sugg = suggest_similar("useWithotItem", ["useWithoutItem", "defaultBlockState"], 2);
        assert_eq!(sugg.first().map(String::as_str), Some("useWithoutItem"));
    }
}
