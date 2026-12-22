//! Sdílená logika aplikace OnZy.

/// Úroveň úsilí určuje pořadí použitelných modelů.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effort {
    Free,
    Medium,
    High,
    Custom,
}

impl Effort {
    pub fn reasoning(self) -> &'static str {
        match self {
            Self::Free => "low",
            Self::Medium | Self::Custom => "medium",
            Self::High => "high",
        }
    }

    /// Vrací pořadí modelu nebo `None`, pokud jej úroveň nepovoluje.
    pub fn rank(self, model: &str, is_free: bool) -> Option<usize> {
        if is_free {
            return (self == Self::Free).then_some(0);
        }
        let order: &[&str] = match self {
            Self::High => &["opus", "astra", "sonnet", "sol"],
            Self::Medium => &["sonnet", "terra", "haiku", "luna"],
            Self::Free | Self::Custom => return None,
        };
        let lower = model.to_lowercase();
        order
            .iter()
            .position(|name| lower.split('-').any(|word| word == *name))
    }
}

#[cfg(test)]
mod tests {
    use super::Effort;

    #[test]
    fn selects_models_by_effort_and_whole_name_component() {
        assert_eq!(Effort::Free.rank("anything", true), Some(0));
        assert_eq!(Effort::High.rank("anything", true), None);
        assert_eq!(Effort::High.rank("claude-OPUS-4", false), Some(0));
        assert_eq!(Effort::Free.rank("model-sonnet-4", false), None);
        assert_eq!(Effort::Medium.rank("model-sonnetish", false), None);
        assert_eq!(Effort::Free.reasoning(), "low");
    }
}

#[cfg(target_os = "macos")]
mod app_builder;
mod code_agent;
pub mod engine;
pub mod flow;
pub mod lang;
mod meter;
pub use meter::AnswerPreview;
pub mod project_checks;
pub mod provider;
#[cfg(target_os = "macos")]
pub mod repair;
pub mod routing;
mod routing_memory;
pub mod setup;
pub mod store;
mod structured;
pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;
pub use serde_json::{Value as V, json};
pub fn id() -> String {
    uuid::Uuid::new_v4().to_string().to_uppercase()
}
pub fn now() -> f64 {
    chrono::Utc::now().timestamp_millis() as f64 / 1000. - 978307200.
}
pub fn s(v: &V) -> &str {
    v.as_str().unwrap_or_default()
}
pub fn list(v: &V) -> &[V] {
    v.as_array().map(Vec::as_slice).unwrap_or_default()
}

pub mod drafts;

pub mod accounts;
pub mod local;
pub mod planner;
pub mod web;
pub mod workspace;

pub mod answers;
pub mod interactive;

pub mod backup;
mod mac_agent;

pub mod connectors;

mod parallel;

pub mod availability;
pub mod online;

pub mod system;

#[cfg(windows)]
mod win_keys;

pub mod transfer;

mod diagnostics;
pub mod documents;
pub mod reliability;
pub mod scripts;
