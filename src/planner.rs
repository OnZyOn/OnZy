use crate::*;

pub fn normalize_plan(text: &str) -> Result<V> {
    let start = text.find('{').ok_or("Chybí plán")?;
    let raw = &text[start..];
    let open = raw.replace("```", "");
    let mut plan = raw
        .rfind('}')
        .and_then(|i| serde_json::from_str::<V>(&raw[..=i]).ok())
        .or_else(|| {
            ["}", "]}"]
                .iter()
                .find_map(|end| serde_json::from_str(&(open.trim().to_owned() + end)).ok())
        })
        .ok_or("Neplatný plán")?;
    if let Some(steps) = plan.get_mut("steps").and_then(V::as_array_mut) {
        for (i, step) in steps.iter_mut().enumerate() {
            if !step.is_object() {
                continue;
            }
            let mut deps = list(&step["dependsOn"])
                .iter()
                .filter_map(V::as_u64)
                .filter(|n| *n > 0 && *n <= i as u64)
                .map(|n| n - 1)
                .collect::<Vec<_>>();
            deps.sort_unstable();
            deps.dedup();
            step["dependsOn"] = json!(deps);
            if !matches!(
                s(&step["kind"]),
                "analysis" | "quick" | "coding" | "writing"
            ) {
                step["kind"] = json!("analysis")
            }
        }
    }
    Ok(plan)
}

/// Resolve a dependency graph of up to six work items without allocating.
/// Each byte stores the prerequisite bitset for one work item.
pub fn onzy_next(graph: u64, waiting: u8, done: u8) -> i32 {
    (0..6)
        .find(|i| waiting & (1 << i) != 0 && ((graph >> (8 * i)) as u8) & !done == 0)
        .unwrap_or(-1)
}

/// Shared quota policy. A paused subscription needs a positive recovery signal.
pub fn onzy_hold(used: f64, active: bool, held: bool) -> bool {
    active && (used >= 95. || held && used >= 90.)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn quota_hysteresis() {
        assert!(onzy_hold(95., true, false));
        assert!(onzy_hold(90., true, true));
        assert!(!onzy_hold(89., true, true));
        assert!(!onzy_hold(99., false, true));
    }
    #[test]
    fn dependencies() {
        let graph = (1 << 8) | (3 << 16);
        assert_eq!(onzy_next(graph, 7, 0), 0);
        assert_eq!(onzy_next(graph, 6, 0), -1);
        assert_eq!(onzy_next(graph, 6, 1), 1);
        assert_eq!(onzy_next(graph, 4, 3), 2);
    }
    #[test]
    fn repair_plan() -> Result<()> {
        let raw = r#"plan {"steps":[{"kind":"quick"},{"kind":"other","dependsOn":[1,1,7,0]}]"#;
        let v = normalize_plan(raw)?;
        assert_eq!(v["steps"][1]["kind"], "analysis");
        assert_eq!(v["steps"][1]["dependsOn"], json!([0]));
        Ok(())
    }
}
