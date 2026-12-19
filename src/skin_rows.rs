//! Keep catalog backgrounds and purchase history on the same skin/chroma rules.
use serde_json::Value;
use std::collections::HashSet;

fn id(value: &Value) -> Option<u64> {
    value.as_u64().or_else(|| value.as_str()?.parse().ok())
}

pub fn skins_only(rows: &[Value]) -> impl Iterator<Item = &Value> {
    // The client nests variants in each parent's chromas array. Use their IDs
    // if a response also exposes individual variants as top-level skin rows.
    let child_ids: HashSet<_> = rows
        .iter()
        .filter_map(|row| row["chromas"].as_array())
        .flatten()
        .filter_map(|child| id(&child["id"]))
        .collect();

    rows.iter().filter(move |row| {
        // Data Dragon's parentSkin is a skin number, including 0 for the base.
        // Its boolean chromas marks a parent *with* variants, not a variant.
        id(&row["parentSkin"]).is_none()
            && row["isChroma"] != true
            && !row["skinType"]
                .as_str()
                .is_some_and(|kind| kind.eq_ignore_ascii_case("chroma"))
            && !id(&row["id"]).is_some_and(|id| child_ids.contains(&id))
    })
}
